//! Who signed a Windows program: the check `install` makes before it runs the EA or Ubisoft installer it downloaded
//! (`legendary-third-party-installer-is-checked-before-it-runs`, D-54 a; the todo
//! `legendary-third-party-installer-is-downloaded-and-run-unchecked`). Neither vendor publishes a hash for the
//! installer it serves from a moving URL, so the file is held to its Authenticode signature instead: `WinVerifyTrust`
//! verifies the signature and its chain, and the leaf certificate of the signer it verified names who signed. This
//! follows Microsoft's "Verifying the Signature of a PE File" sample, revocation unchecked as there.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Security::Cryptography::{
    CertGetNameStringW, CERT_CONTEXT, CERT_NAME_SIMPLE_DISPLAY_TYPE,
};
use windows_sys::Win32::Security::WinTrust::{
    WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_FILE_INFO, WTD_CHOICE_FILE,
    WTD_REVOKE_NONE, WTD_SAFER_FLAG, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
};

/// The file has no signature, a broken one, or a chain Windows does not trust.
const UNSIGNED: &str = "unsigned";
/// Windows trusts the file and its signer could not be read.
const UNCHECKED: &str = "unchecked";

/// The state a verify call leaves open, closed when it goes, whatever was read from it.
struct VerifyState<'a> {
    action: GUID,
    data: &'a mut WINTRUST_DATA,
}

impl VerifyState<'_> {
    fn call(&mut self) -> i32 {
        // SAFETY: `action` and `data` are live for the call, and `data` points at a file info and a path that outlive
        // this value. `INVALID_HANDLE_VALUE` as the window is the documented "no interactive user".
        unsafe {
            WinVerifyTrust(
                INVALID_HANDLE_VALUE,
                &mut self.action,
                std::ptr::from_mut::<WINTRUST_DATA>(self.data).cast(),
            )
        }
    }
}

impl Drop for VerifyState<'_> {
    fn drop(&mut self) {
        self.data.dwStateAction = WTD_STATEACTION_CLOSE;
        self.call();
    }
}

/// The signer of `path` once Windows has verified its signature and chain: the leaf certificate's simple display
/// name. It hashes the whole file, so an async caller runs it on a blocking thread.
pub(crate) fn authenticode_signer(path: &Path) -> Result<String, &'static str> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: wide.as_ptr(),
        hFile: std::ptr::null_mut(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    // SAFETY: `WINTRUST_DATA` is a plain C struct whose all-zero bytes are a valid value (null pointers, zero flags).
    let mut data: WINTRUST_DATA = unsafe { std::mem::zeroed() };
    data.cbStruct = std::mem::size_of::<WINTRUST_DATA>() as u32;
    data.dwUIChoice = WTD_UI_NONE;
    data.fdwRevocationChecks = WTD_REVOKE_NONE;
    data.dwUnionChoice = WTD_CHOICE_FILE;
    data.Anonymous.pFile = &mut file;
    data.dwStateAction = WTD_STATEACTION_VERIFY;
    // No cache-only URL retrieval: a fresh machine may have to fetch a root to build the chain.
    data.dwProvFlags = WTD_SAFER_FLAG;

    let mut state = VerifyState {
        action: WINTRUST_ACTION_GENERIC_VERIFY_V2,
        data: &mut data,
    };
    if state.call() != 0 {
        return Err(UNSIGNED);
    }
    // The name is read while the state is open; `state` closes it on the way out.
    signer_of(state.data).ok_or(UNCHECKED)
}

/// The leaf certificate's name of the first signer of a verified state.
fn signer_of(data: &WINTRUST_DATA) -> Option<String> {
    // SAFETY: `hWVTStateData` is the state of a verify call that answered 0 and is not closed yet. The provider data,
    // the signer and its chain belong to that state, and each pointer is checked before it is read.
    unsafe {
        let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
        if provider.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
        if signer.is_null() || (*signer).csCertChain < 1 || (*signer).pasCertChain.is_null() {
            return None;
        }
        // The chain starts at the signer's own certificate.
        display_name((*(*signer).pasCertChain).pCert)
    }
}

/// The simple display name of a certificate.
///
/// # Safety
///
/// `certificate` is null or points at a live certificate context.
unsafe fn display_name(certificate: *const CERT_CONTEXT) -> Option<String> {
    if certificate.is_null() {
        return None;
    }
    // SAFETY: the certificate is live, and a null buffer of length 0 asks for the length, the NUL included.
    let length = unsafe {
        CertGetNameStringW(
            certificate,
            CERT_NAME_SIMPLE_DISPLAY_TYPE,
            0,
            std::ptr::null(),
            std::ptr::null_mut(),
            0,
        )
    };
    // 1 is the NUL alone: no name.
    if length <= 1 {
        return None;
    }
    let mut name = vec![0u16; length as usize];
    // SAFETY: the certificate is live, and `name` holds the `length` units the call is told it may write.
    let written = unsafe {
        CertGetNameStringW(
            certificate,
            CERT_NAME_SIMPLE_DISPLAY_TYPE,
            0,
            std::ptr::null(),
            name.as_mut_ptr(),
            length,
        )
    };
    if written <= 1 {
        return None;
    }
    name.truncate(written as usize - 1);
    String::from_utf16(&name).ok()
}
