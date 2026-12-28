// Check the publisher of the leaf certificate from the same state that
// WinVerifyTrust accepted. A matching file name alone is not sufficient.
use std::path::Path;

#[cfg(any(windows, test))]
fn publisher(value: &str) -> bool {
    ["Skutta Software", "Skutta Software GmbH"]
        .iter()
        .any(|name| value.trim().eq_ignore_ascii_case(name))
}

pub fn verified(path: &Path) -> bool {
    if !path.file_name().is_some_and(|name| {
        name.eq_ignore_ascii_case("wallpaper64.exe") || name.eq_ignore_ascii_case("wallpaper32.exe")
    }) || !path.is_file()
    {
        return false;
    }
    #[cfg(windows)]
    {
        signed(path)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn signed(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::{
            Foundation::HWND,
            Security::{Cryptography::*, WinTrust::*},
        },
        core::PCWSTR,
    };
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(path.as_ptr()),
        ..Default::default()
    };
    let mut trust = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    unsafe {
        let ok = WinVerifyTrustEx(HWND::default(), &mut action, &mut trust) == 0;
        let valid = ok
            && !trust.hWVTStateData.is_invalid()
            && (|| {
                let data = WTHelperProvDataFromStateData(trust.hWVTStateData);
                if data.is_null() {
                    return false;
                }
                let signer = WTHelperGetProvSignerFromChain(data, 0, false, 0);
                if signer.is_null() {
                    return false;
                }
                let Some(cert) = WTHelperGetProvCertFromChain(signer, 0).as_ref() else {
                    return false;
                };
                if cert.pCert.is_null() {
                    return false;
                }
                // Subject organization and common name, never an issuer name.
                [c"2.5.4.10", c"2.5.4.3"].iter().any(|oid| {
                    let mut buf = [0u16; 256];
                    let n = CertGetNameStringW(
                        cert.pCert,
                        CERT_NAME_ATTR_TYPE,
                        0,
                        Some(oid.as_ptr().cast()),
                        Some(&mut buf),
                    ) as usize;
                    n > 1 && n < buf.len() && publisher(&String::from_utf16_lossy(&buf[..n - 1]))
                })
            })();
        trust.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrustEx(HWND::default(), &mut action, &mut trust);
        valid
    }
}

#[test]
fn only_expected_publisher_and_signed_programs() {
    assert!(publisher("Skutta Software GmbH"));
    assert!(publisher("SKUTTA SOFTWARE"));
    assert!(!publisher("Fake Skutta Software GmbH"));
    assert!(!publisher("Skutta Software GmbH Test"));
    let dir = std::env::temp_dir().join(format!("mr-unsigned-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("wallpaper64.exe");
    std::fs::write(&file, b"unsigned test file").unwrap();
    assert!(!verified(&file));
    std::fs::remove_dir_all(dir).unwrap();
}
