//! Tạo khóa ký bản cập nhật của VieTask, chạy một lần trên máy của chủ dự án.
//!
//! Khóa bí mật chỉ đi qua bộ nhớ tạm để dán vào GitHub: không hiện ra màn
//! hình, không ghi ra tệp, không vào lịch sử hay đồng bộ của bộ nhớ tạm. Khi
//! bấm Enter, nó được thay bằng khóa công khai.
use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use minisign::{KeyAlgorithm, KeyPair};

/// Hai khóa của một cặp, mỗi khóa một dòng chữ.
struct Keys {
    secret: String,
    public: String,
}

fn generate() -> Result<Keys> {
    let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519)?;
    Ok(Keys {
        secret: STANDARD.encode(pair.sk.to_box(Some("VieTask"))?.to_string()),
        public: STANDARD.encode(pair.pk.to_box()?.to_string()),
    })
}

#[cfg(windows)]
mod clipboard {
    use anyhow::{Context, Result};
    use windows::Win32::Foundation::{HANDLE, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
    };
    use windows::core::{PCWSTR, w};

    const CF_UNICODETEXT: u32 = 13;

    pub struct Clipboard(HWND);

    impl Clipboard {
        pub fn new() -> Result<Self> {
            // Bộ nhớ tạm cần một cửa sổ làm chủ; cửa sổ này không hiện ra.
            let window = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!(""),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    None,
                    None,
                )
            }
            .context("không tạo được cửa sổ ẩn")?;
            Ok(Self(window))
        }

        /// Đặt `text` vào bộ nhớ tạm; `secret` thì không cho lưu vào lịch sử
        /// (Win+V) và không cho đồng bộ sang máy khác.
        pub fn set(&self, text: &str, secret: bool) -> Result<()> {
            unsafe {
                OpenClipboard(Some(self.0)).context("bộ nhớ tạm đang bận")?;
                let done = (|| {
                    EmptyClipboard()?;
                    if secret {
                        for name in [
                            w!("ExcludeClipboardContentFromMonitorProcessing"),
                            w!("CanIncludeInClipboardHistory"),
                            w!("CanUploadToCloudClipboard"),
                        ] {
                            put(format(name), &0u32.to_le_bytes())?;
                        }
                    }
                    let wide: Vec<u8> = text
                        .encode_utf16()
                        .chain([0])
                        .flat_map(u16::to_le_bytes)
                        .collect();
                    put(CF_UNICODETEXT, &wide)
                })();
                let _ = CloseClipboard();
                done.context("không ghi được vào bộ nhớ tạm")
            }
        }
    }

    unsafe fn format(name: PCWSTR) -> u32 {
        unsafe { RegisterClipboardFormatW(name) }
    }

    unsafe fn put(format: u32, bytes: &[u8]) -> windows::core::Result<()> {
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
            let to = GlobalLock(memory).cast::<u8>();
            if to.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
            let _ = GlobalUnlock(memory);
            SetClipboardData(format, Some(HANDLE(memory.0)))?;
        }
        Ok(())
    }
}

#[cfg(windows)]
fn run() -> Result<()> {
    unsafe {
        let _ = windows::Win32::System::Console::SetConsoleOutputCP(65001);
    }
    let enter = || {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).map(drop)
    };
    println!("TẠO KHÓA KÝ BẢN CẬP NHẬT VIETASK");
    println!();
    println!("Khóa này quyết định bản nào được phép cài vào máy bạn và máy bạn bè.");
    println!("Chỉ chạy một lần. Chạy lại sẽ ra khóa khác, khi đó mọi người phải cài tay lại.");
    println!();
    println!("Hãy mở sẵn ô Value của secret VIETASK_SIGNING_KEY trên GitHub,");
    println!("rồi bấm Enter để tạo khóa.");
    enter()?;
    let keys = generate()?;
    let clipboard = clipboard::Clipboard::new()?;
    clipboard.set(&keys.secret, true)?;
    println!("1. Khóa bí mật đang nằm trong bộ nhớ tạm. Hãy dán (Ctrl+V) vào ô Value trên");
    println!("   GitHub rồi bấm Add secret. Đừng dán vào nơi nào khác, kể cả khung chat.");
    println!();
    println!("   Lưu trên GitHub xong thì quay lại đây, bấm Enter.");
    enter()?;
    clipboard.set(&keys.public, false)?;
    println!("2. Khóa bí mật đã được xóa khỏi bộ nhớ tạm. Giờ trong đó là khóa công khai:");
    println!();
    println!("{}", keys.public);
    println!();
    println!("   Khóa này không cần giữ kín. Hãy dán nó cho Claude để gắn vào VieTask.");
    println!();
    println!("Xong. Bấm Enter để đóng.");
    enter()?;
    Ok(())
}

#[cfg(windows)]
fn main() {
    if let Err(error) = run().context("Chưa tạo được khóa") {
        println!("{error:#}");
        println!("Bấm Enter để đóng.");
        let _ = std::io::stdin().read_line(&mut String::new());
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() -> Result<()> {
    let _ = generate().context("tạo khóa")?;
    anyhow::bail!("chỉ chạy trên Windows")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_pair_signs_what_its_public_key_accepts() {
        let keys = generate().unwrap();
        let text = |key: &str| String::from_utf8(STANDARD.decode(key).unwrap()).unwrap();
        let secret = minisign::SecretKeyBox::from_string(&text(&keys.secret))
            .unwrap()
            .into_unencrypted_secret_key()
            .unwrap();
        let signature =
            minisign::sign(None, &secret, &b"data"[..], Some("version:1.2.3"), None).unwrap();
        let public = minisign_verify::PublicKey::decode(&text(&keys.public)).unwrap();
        let signature = minisign_verify::Signature::decode(&signature.to_string()).unwrap();
        assert!(public.verify(b"data", &signature, false).is_ok());
        assert!(public.verify(b"other", &signature, false).is_err());
        assert!(!keys.public.contains(&keys.secret));
    }

    #[cfg(windows)]
    #[test]
    fn the_clipboard_takes_a_secret() {
        // Máy build có thể không có bộ nhớ tạm dùng được; có thì phải ghi được.
        if let Ok(clipboard) = clipboard::Clipboard::new() {
            clipboard.set("thử", true).unwrap();
            clipboard.set("", false).unwrap();
        }
    }
}
