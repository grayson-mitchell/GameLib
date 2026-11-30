//! `utils/systeminfo/gpu/pci_ids.ts`: the names of a GPU's device and vendor, from the `pci.ids` DNS
//! mirror, through two 7-day caches (`store_cache/pci_ids_device`, `store_cache/pci_ids_vendor`) that keep
//! their on-disk names and shape, so a rolled-back build reads what Rust wrote (87 D-07).
//!
//! The whole naming step (every GPU's device and vendor lookups together) is bounded by one deadline,
//! [`NAMING_TIMEOUT`]: after it only the two caches answer, so a resolver that never answers holds a
//! launch for one bound, not one per lookup (todo 2026-11-26, 88.1-REVIEW WR-03). A GPU left out because
//! a lookup failed, rather than because `pci.ids` has no name for it, marks the naming incomplete
//! ([`NamedGpus::complete`]) so the read that holds it is not kept.

use std::io;
use std::task::Poll;
use std::time::Duration;

use gamelib_store::json::Json;
use serde_json::{json, Value};
use tokio::time::Instant;

use super::dns::{TxtAnswer, TxtResolver};
use super::gpu::PartialGpu;
use crate::cache_view::{CacheView, PCI_IDS_DEVICE, PCI_IDS_VENDOR};
use crate::ctx::InfoCtx;

/// `GPUInfo` with both names found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuInfo {
    pub gpu: PartialGpu,
    pub device_string: String,
    pub vendor_string: String,
}

impl GpuInfo {
    /// The fields of the TS object: the ids and driver, then the two names.
    pub fn to_value(&self) -> Value {
        let mut value = self.gpu.to_value();
        if let Some(fields) = value.as_object_mut() {
            fields.insert("deviceString".into(), json!(self.device_string));
            fields.insert("vendorString".into(), json!(self.vendor_string));
        }
        value
    }
}

/// The two lookup caches (`createPciIdCaches`).
pub struct PciCaches {
    device: CacheView,
    vendor: CacheView,
}

impl PciCaches {
    /// Opens both over the context's StoreHost. A cache file that is not a JSON object is an error and
    /// is never overwritten.
    pub fn open(ctx: &InfoCtx) -> io::Result<PciCaches> {
        let open =
            |params| CacheView::open(&ctx.host, &ctx.paths.user_data, params, ctx.clock.clone());
        Ok(PciCaches {
            device: open(PCI_IDS_DEVICE)?,
            vendor: open(PCI_IDS_VENDOR)?,
        })
    }
}

/// The one bound over the whole naming step: every GPU's device and vendor lookups together. It is
/// taken once, when the step starts. After it no lookup is sent, and only the two on-disk caches answer
/// (todo 2026-11-26, 88.1-REVIEW WR-03). Each lookup also has its own, longer-lived bound
/// ([`super::dns::LOOKUP_TIMEOUT`], the same 5 s), so one resolver that never answers uses the whole
/// budget and the GPUs after it are named from the caches alone.
pub const NAMING_TIMEOUT: Duration = Duration::from_secs(5);

/// What [`populate_device_and_vendor_name`] learned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedGpus {
    /// The GPUs with both names, in the order they were listed.
    pub gpus: Vec<GpuInfo>,
    /// False when at least one GPU was left out because one of its two names could not be fetched
    /// ([`TxtAnswer::Failed`]) and neither was a definite [`TxtAnswer::NoAnswer`]. A GPU `pci.ids` has no
    /// name for is left out whatever the network does, so it does not make the naming incomplete.
    pub complete: bool,
}

/// A cached name, when there is a usable one (`if (cached) return cached`: a non-empty string).
fn cached_name(view: &CacheView, key: &str) -> Option<String> {
    match view.get_opt(key) {
        Some(Json::Str(name)) if !name.is_empty() => Some(name),
        _ => None,
    }
}

/// `pciIdDnsQuery(key.replaceAll('_', '.'))`: the cache key spells the ids with `_`, the DNS name with
/// `.`. An empty answer is no answer (the TS treated `''` and `false` alike). Nothing is sent once
/// `deadline` has passed, and a lookup still out at `deadline` is dropped (its resolver future owns its
/// registrant and socket), both answering [`TxtAnswer::Failed`].
async fn dns_query(resolver: &dyn TxtResolver, key: &str, deadline: Instant) -> TxtAnswer {
    if Instant::now() >= deadline {
        return TxtAnswer::Failed;
    }
    let name = format!("{}.pci.id.ucw.cz", key.replace('_', "."));
    let mut lookup = resolver.lookup_answer(&name);
    // A lookup that answers at its first poll (a scripted resolver) needs no timer, so a runtime built
    // without a time driver (the sysinfo golden's) still runs. One that is still out is bounded.
    let first = std::future::poll_fn(|cx| Poll::Ready(lookup.as_mut().poll(cx))).await;
    let answer = match first {
        Poll::Ready(answer) => answer,
        Poll::Pending => match tokio::time::timeout_at(deadline, lookup).await {
            Ok(answer) => answer,
            Err(_) => return TxtAnswer::Failed,
        },
    };
    match answer {
        TxtAnswer::Found(text) if text.is_empty() => TxtAnswer::NoAnswer,
        answer => answer,
    }
}

/// `lookupKey` of `lookupDeviceString`: the cache, then DNS, remembering a found name. A cached name
/// answers even after `deadline`.
async fn lookup_key(
    view: &CacheView,
    resolver: &dyn TxtResolver,
    key: &str,
    deadline: Instant,
) -> io::Result<TxtAnswer> {
    if let Some(cached) = cached_name(view, key) {
        return Ok(TxtAnswer::Found(cached));
    }
    let result = dns_query(resolver, key, deadline).await;
    if let TxtAnswer::Found(name) = &result {
        view.set(key, Json::Str(name.clone()))?;
    }
    Ok(result)
}

/// `lookupDeviceString`: with both subsystem ids, the sub-id name first, then the plain one, written
/// back under the sub-id key so the next run does not ask again. The write-back happens only after a
/// definite no-answer for the sub-id key, never after a sub-id lookup that failed or was cut off by the
/// deadline: the deadline makes cut-off sub-id lookups common for the second and later GPUs, and saving
/// the generic name there would pin it under the sub-id key for the 7-day cache life.
pub async fn lookup_device_string(
    caches: &PciCaches,
    resolver: &dyn TxtResolver,
    vendor_id: &str,
    device_id: &str,
    subvendor_id: Option<&str>,
    subdevice_id: Option<&str>,
    deadline: Instant,
) -> io::Result<TxtAnswer> {
    let plain_key = format!("{device_id}_{vendor_id}");
    let (Some(subvendor_id), Some(subdevice_id)) = (
        subvendor_id.filter(|id| !id.is_empty()),
        subdevice_id.filter(|id| !id.is_empty()),
    ) else {
        return lookup_key(&caches.device, resolver, &plain_key, deadline).await;
    };
    let sub_key = format!("{subdevice_id}_{subvendor_id}_{device_id}_{vendor_id}");
    let sub = lookup_key(&caches.device, resolver, &sub_key, deadline).await?;
    if matches!(sub, TxtAnswer::Found(_)) {
        return Ok(sub);
    }
    // No name for this specific subsystem: the plain device and vendor ids.
    let plain = lookup_key(&caches.device, resolver, &plain_key, deadline).await?;
    Ok(match plain {
        TxtAnswer::Found(name) => {
            // Only a definite no-answer for the sub-id key saves the plain name under it.
            if sub == TxtAnswer::NoAnswer {
                caches.device.set(&sub_key, Json::Str(name.clone()))?;
            }
            TxtAnswer::Found(name)
        }
        TxtAnswer::Failed => TxtAnswer::Failed,
        // The plain name is missing too, but a sub-id lookup that failed may have had an answer.
        TxtAnswer::NoAnswer if sub == TxtAnswer::Failed => TxtAnswer::Failed,
        TxtAnswer::NoAnswer => TxtAnswer::NoAnswer,
    })
}

/// `lookupVendorString`.
pub async fn lookup_vendor_string(
    caches: &PciCaches,
    resolver: &dyn TxtResolver,
    vendor_id: &str,
    deadline: Instant,
) -> io::Result<TxtAnswer> {
    if let Some(cached) = cached_name(&caches.vendor, vendor_id) {
        return Ok(TxtAnswer::Found(cached));
    }
    let result = dns_query(resolver, vendor_id, deadline).await;
    if let TxtAnswer::Found(name) = &result {
        caches.vendor.set(vendor_id, Json::Str(name.clone()))?;
    }
    Ok(result)
}

/// `populateDeviceAndVendorName`: each GPU in turn gets its device name, then its vendor name (both are
/// looked up before either is checked), and one missing either is dropped from the list. The ids are
/// lowercased for the lookup, as the TS did. The whole step is bounded by [`NAMING_TIMEOUT`].
pub async fn populate_device_and_vendor_name(
    caches: &PciCaches,
    resolver: &dyn TxtResolver,
    partial: Vec<PartialGpu>,
) -> io::Result<NamedGpus> {
    populate_within(caches, resolver, partial, NAMING_TIMEOUT).await
}

/// [`populate_device_and_vendor_name`] with the deadline's length given (a test takes a short one).
pub(crate) async fn populate_within(
    caches: &PciCaches,
    resolver: &dyn TxtResolver,
    partial: Vec<PartialGpu>,
    bound: Duration,
) -> io::Result<NamedGpus> {
    let deadline = Instant::now() + bound;
    let mut full = Vec::new();
    let mut complete = true;
    for gpu in partial {
        let vendor_id = gpu.vendor_id.to_lowercase();
        let device_id = gpu.device_id.to_lowercase();
        let subvendor_id = gpu.subvendor_id.as_deref().map(str::to_lowercase);
        let subdevice_id = gpu.subdevice_id.as_deref().map(str::to_lowercase);

        let device = lookup_device_string(
            caches,
            resolver,
            &vendor_id,
            &device_id,
            subvendor_id.as_deref(),
            subdevice_id.as_deref(),
            deadline,
        )
        .await?;
        let vendor = lookup_vendor_string(caches, resolver, &vendor_id, deadline).await?;
        let (TxtAnswer::Found(device_string), TxtAnswer::Found(vendor_string)) = (&device, &vendor)
        else {
            // Dropped. A resolver failure with no definite no-answer beside it may have cost the GPU
            // its name, so the list is not the whole truth.
            let failed = device == TxtAnswer::Failed || vendor == TxtAnswer::Failed;
            let definite = device == TxtAnswer::NoAnswer || vendor == TxtAnswer::NoAnswer;
            if failed && !definite {
                complete = false;
            }
            continue;
        };
        full.push(GpuInfo {
            gpu,
            device_string: device_string.clone(),
            vendor_string: vendor_string.clone(),
        });
    }
    Ok(NamedGpus {
        gpus: full,
        complete,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use gamelib_core::clock::SystemClock;
    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;

    use super::*;
    use crate::ctx::Platform;
    use crate::http::{Http, HttpFuture, Request};

    struct NoHttp;

    impl Http for NoHttp {
        fn send(&self, _request: Request) -> HttpFuture<'_> {
            Box::pin(std::future::pending())
        }
    }

    fn info_ctx(home: &FakeHome) -> InfoCtx {
        let dir = home.root().join("userData");
        std::fs::create_dir_all(dir.join("store_cache")).unwrap();
        InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Linux,
            crate::ctx::InfoPaths {
                app_folder: dir.clone(),
                user_data: dir,
                temp: home.root().join("temp"),
                public_dir: None,
            },
            "9.8.7".to_string(),
            Shutdown::new(),
            Arc::new(NoHttp),
        )
    }

    #[derive(Clone)]
    enum Script {
        Found(&'static str),
        NoAnswer,
        Failed,
        Hang,
    }

    /// A resolver scripted by full DNS name; an unlisted name has no answer. Every asked name is kept.
    struct Scripted {
        answers: HashMap<String, Script>,
        asked: Mutex<Vec<String>>,
    }

    impl Scripted {
        fn new(answers: &[(&str, Script)]) -> Scripted {
            Scripted {
                answers: answers
                    .iter()
                    .map(|(name, script)| (format!("{name}.pci.id.ucw.cz"), script.clone()))
                    .collect(),
                asked: Mutex::new(Vec::new()),
            }
        }

        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl TxtResolver for Scripted {
        fn lookup(&self, name: &str) -> BoxFuture<Option<String>> {
            let answer = self.lookup_answer(name);
            Box::pin(async move {
                match answer.await {
                    TxtAnswer::Found(text) => Some(text),
                    _ => None,
                }
            })
        }

        fn lookup_answer(&self, name: &str) -> BoxFuture<TxtAnswer> {
            self.asked.lock().unwrap().push(name.to_string());
            let script = self.answers.get(name).cloned().unwrap_or(Script::NoAnswer);
            Box::pin(async move {
                match script {
                    Script::Found(text) => TxtAnswer::Found(text.to_string()),
                    Script::NoAnswer => TxtAnswer::NoAnswer,
                    Script::Failed => TxtAnswer::Failed,
                    Script::Hang => std::future::pending().await,
                }
            })
        }
    }

    /// A GPU of vendor `1002`, the given device, and an optional `(subvendor, subdevice)`.
    fn gpu(device: &str, sub: Option<(&str, &str)>) -> PartialGpu {
        PartialGpu {
            vendor_id: "1002".into(),
            device_id: device.into(),
            subvendor_id: sub.map(|(vendor, _)| vendor.to_string()),
            subdevice_id: sub.map(|(_, device)| device.to_string()),
            driver_version: None,
        }
    }

    /// The bound of a test that must not hang CI: a hung step fails here instead.
    async fn named(
        caches: &PciCaches,
        resolver: &Scripted,
        gpus: Vec<PartialGpu>,
        bound: Duration,
    ) -> NamedGpus {
        tokio::time::timeout(
            Duration::from_secs(10),
            populate_within(caches, resolver, gpus, bound),
        )
        .await
        .expect("the naming step ended")
        .unwrap()
    }

    #[tokio::test]
    async fn a_resolver_that_never_answers_holds_the_naming_step_for_one_bound() {
        let home = FakeHome::new("pci-ids-");
        let ctx = info_ctx(&home);
        let caches = PciCaches::open(&ctx).unwrap();
        let resolver = Scripted::new(&[
            ("5678.1234.73bf.1002", Script::Hang),
            ("73bf.1002", Script::Hang),
            ("1002", Script::Hang),
            ("5678.1234.73a0.1002", Script::Hang),
            ("73a0.1002", Script::Hang),
        ]);
        let gpus = vec![
            gpu("73bf", Some(("1234", "5678"))),
            gpu("73a0", Some(("1234", "5678"))),
        ];
        let started = std::time::Instant::now();
        let result = named(&caches, &resolver, gpus, Duration::from_millis(300)).await;
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(300), "{took:?}");
        assert!(took < Duration::from_secs(2), "{took:?}");
        assert!(result.gpus.is_empty());
        assert!(!result.complete);
        assert_eq!(resolver.asked().len(), 1, "{:?}", resolver.asked());
    }

    #[tokio::test]
    async fn a_failed_lookup_drops_the_gpu_and_marks_the_naming_incomplete() {
        let home = FakeHome::new("pci-ids-");
        let ctx = info_ctx(&home);
        let caches = PciCaches::open(&ctx).unwrap();
        let resolver = Scripted::new(&[
            ("73bf.1002", Script::Failed),
            (
                "1002",
                Script::Found("Advanced Micro Devices, Inc. [AMD/ATI]"),
            ),
        ]);
        let result = named(
            &caches,
            &resolver,
            vec![gpu("73bf", None)],
            Duration::from_secs(1),
        )
        .await;
        assert!(result.gpus.is_empty());
        assert!(!result.complete);

        let home = FakeHome::new("pci-ids-");
        let ctx = info_ctx(&home);
        let caches = PciCaches::open(&ctx).unwrap();
        let resolver = Scripted::new(&[
            ("73bf.1002", Script::NoAnswer),
            (
                "1002",
                Script::Found("Advanced Micro Devices, Inc. [AMD/ATI]"),
            ),
        ]);
        let result = named(
            &caches,
            &resolver,
            vec![gpu("73bf", None)],
            Duration::from_secs(1),
        )
        .await;
        assert!(result.gpus.is_empty());
        assert!(result.complete);
    }

    const AMD: &str = "Advanced Micro Devices, Inc. [AMD/ATI]";

    #[tokio::test]
    async fn a_failed_sub_id_lookup_is_not_written_back_but_a_missing_one_is() {
        let sub_key = "5678_1234_73bf_1002";
        for (sub, saved) in [(Script::Failed, false), (Script::NoAnswer, true)] {
            let home = FakeHome::new("pci-ids-");
            let ctx = info_ctx(&home);
            let caches = PciCaches::open(&ctx).unwrap();
            let resolver = Scripted::new(&[
                ("5678.1234.73bf.1002", sub),
                ("73bf.1002", Script::Found("Navi 21")),
                ("1002", Script::Found(AMD)),
            ]);
            let result = named(
                &caches,
                &resolver,
                vec![gpu("73bf", Some(("1234", "5678")))],
                Duration::from_secs(1),
            )
            .await;
            assert_eq!(result.gpus.len(), 1);
            assert_eq!(result.gpus[0].device_string, "Navi 21");
            assert!(result.complete);
            assert_eq!(
                cached_name(&caches.device, sub_key),
                saved.then(|| "Navi 21".to_string())
            );
            // The plain name itself is always remembered.
            assert_eq!(
                cached_name(&caches.device, "73bf_1002"),
                Some("Navi 21".to_string())
            );
        }
    }

    #[tokio::test]
    async fn cached_names_still_name_a_gpu_after_the_deadline() {
        let home = FakeHome::new("pci-ids-");
        let ctx = info_ctx(&home);
        let caches = PciCaches::open(&ctx).unwrap();
        caches
            .device
            .set("73a0_1002", Json::Str("Navi 22".into()))
            .unwrap();
        caches.vendor.set("1002", Json::Str(AMD.into())).unwrap();
        let resolver = Scripted::new(&[
            ("73bf.1002", Script::Hang),
            ("1002", Script::Hang),
            ("73a0.1002", Script::Hang),
        ]);
        // GPU 1 has no device name cached and uses up the deadline; GPU 2 has both names cached.
        let gpus = vec![gpu("73bf", None), gpu("73a0", None)];
        let result = named(&caches, &resolver, gpus, Duration::from_millis(300)).await;
        assert_eq!(result.gpus.len(), 1);
        assert_eq!(result.gpus[0].gpu.device_id, "73a0");
        assert_eq!(result.gpus[0].device_string, "Navi 22");
        assert_eq!(result.gpus[0].vendor_string, AMD);
        assert!(!result.complete);
        assert_eq!(
            resolver.asked(),
            vec!["73bf.1002.pci.id.ucw.cz".to_string()]
        );
    }

    #[tokio::test]
    async fn a_definite_no_answer_keeps_the_naming_complete_beside_a_failed_lookup() {
        let home = FakeHome::new("pci-ids-");
        let ctx = info_ctx(&home);
        let caches = PciCaches::open(&ctx).unwrap();
        let resolver = Scripted::new(&[("73bf.1002", Script::NoAnswer), ("1002", Script::Failed)]);
        let result = named(
            &caches,
            &resolver,
            vec![gpu("73bf", None)],
            Duration::from_secs(1),
        )
        .await;
        assert!(result.gpus.is_empty());
        assert!(result.complete);
    }
}
