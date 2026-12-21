//! Access the clipboard.
use crate::core::clipboard::{Content, Error, Kind};

pub use platform::*;

impl Default for Clipboard {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod platform {
    use super::*;

    use std::sync::{Arc, Mutex};
    use std::thread;

    /// A buffer for short-term storage and transfer within and between
    /// applications.
    pub struct Clipboard {
        state: State,
    }

    enum State {
        Connected {
            clipboard: Arc<Mutex<arboard::Clipboard>>,
        },
        Unavailable,
    }

    impl Clipboard {
        /// Creates a new [`Clipboard`] for the given window.
        pub fn new() -> Self {
            let clipboard = arboard::Clipboard::new();

            let state = match clipboard {
                Ok(clipboard) => State::Connected {
                    clipboard: Arc::new(Mutex::new(clipboard)),
                },
                Err(_) => State::Unavailable,
            };

            Clipboard { state }
        }

        /// Reads the current content of the [`Clipboard`] as text.
        pub fn read(
            &self,
            kind: Kind,
            callback: impl FnOnce(Result<Content, Error>) + Send + 'static,
        ) {
            #[cfg(all(
                feature = "wayland",
                any(
                    target_os = "linux",
                    target_os = "freebsd",
                    target_os = "dragonfly",
                    target_os = "openbsd",
                    target_os = "netbsd"
                )
            ))]
            if wayland::is_available() {
                let _ = thread::spawn(move || {
                    callback(wayland::read(kind));
                });
                return;
            }

            let State::Connected { clipboard } = &self.state else {
                callback(Err(Error::ClipboardUnavailable));
                return;
            };

            let clipboard = clipboard.clone();

            let _ = thread::spawn(move || {
                let Ok(mut clipboard) = clipboard.lock() else {
                    callback(Err(Error::ClipboardUnavailable));
                    return;
                };

                let get = clipboard.get();

                let result = match kind {
                    Kind::Text => get.text().map(Content::Text),
                    Kind::Html => get.html().map(Content::Html),
                    #[cfg(feature = "image")]
                    Kind::Image => get.image().map(|image| {
                        let rgba = crate::core::Bytes::from_owner(image.bytes);
                        let size = crate::core::Size {
                            width: image.width as u32,
                            height: image.height as u32,
                        };

                        Content::Image(crate::core::clipboard::Image { rgba, size })
                    }),
                    Kind::Files => get.file_list().map(Content::Files),
                    kind => {
                        log::warn!("unsupported clipboard kind: {kind:?}");

                        Err(arboard::Error::ContentNotAvailable)
                    }
                }
                .map_err(to_error);

                callback(result);
            });
        }

        /// Writes the given text contents to the [`Clipboard`].
        pub fn write(
            &mut self,
            content: Content,
            callback: impl FnOnce(Result<(), Error>) + Send + 'static,
        ) {
            #[cfg(all(
                feature = "wayland",
                any(
                    target_os = "linux",
                    target_os = "freebsd",
                    target_os = "dragonfly",
                    target_os = "openbsd",
                    target_os = "netbsd"
                )
            ))]
            if wayland::is_available() {
                let _ = thread::spawn(move || {
                    callback(wayland::write(&content));
                });
                return;
            }

            let State::Connected { clipboard } = &self.state else {
                callback(Err(Error::ClipboardUnavailable));
                return;
            };

            let clipboard = clipboard.clone();

            let _ = thread::spawn(move || {
                callback(write_arboard(&clipboard, content));
            });
        }
    }

    fn write_arboard(
        clipboard: &Arc<Mutex<arboard::Clipboard>>,
        content: Content,
    ) -> Result<(), Error> {
        let Ok(mut clipboard) = clipboard.lock() else {
            return Err(Error::ClipboardUnavailable);
        };

        let set = clipboard.set();

        match content {
            Content::Text(text) => set.text(text),
            Content::Html(html) => set.html(html, None),
            #[cfg(feature = "image")]
            Content::Image(image) => set.image(arboard::ImageData {
                bytes: image.rgba.as_ref().into(),
                width: image.size.width as usize,
                height: image.size.height as usize,
            }),
            Content::Files(files) => set.file_list(&files),
            content => {
                log::warn!("unsupported clipboard content: {content:?}");

                Err(arboard::Error::ClipboardNotSupported)
            }
        }
        .map_err(to_error)
    }

    #[cfg(all(
        feature = "wayland",
        any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "dragonfly",
            target_os = "openbsd",
            target_os = "netbsd"
        )
    ))]
    mod wayland {
        use super::*;
        use winit::platform::wayland::clipboard as wl_clipboard;
        use winit::platform::wayland::dnd::parse_uri_list_bytes;

        const TEXT_MIMES: &[&str] = &[
            "text/plain;charset=utf-8",
            "UTF8_STRING",
            "text/plain",
            "STRING",
        ];
        const HTML_MIMES: &[&str] = &["text/html", "text/html;charset=utf-8"];
        const FILES_MIMES: &[&str] = &["text/uri-list"];
        #[cfg(feature = "image")]
        const IMAGE_MIMES: &[&str] = &["image/png", "image/jpeg", "image/bmp", "image/webp"];

        pub(super) fn is_available() -> bool {
            wl_clipboard::is_available()
        }

        pub(super) fn read(kind: Kind) -> Result<Content, Error> {
            match kind {
                Kind::Text => {
                    let Some((_mime, bytes)) =
                        wl_clipboard::read_clipboard(TEXT_MIMES).map_err(map_wl_error)?
                    else {
                        return Err(Error::ContentNotAvailable);
                    };
                    decode_text_bytes(&bytes).map(Content::Text)
                }
                Kind::Html => {
                    let Some((_mime, bytes)) =
                        wl_clipboard::read_clipboard(HTML_MIMES).map_err(map_wl_error)?
                    else {
                        return Err(Error::ContentNotAvailable);
                    };
                    decode_html_bytes(&bytes).map(Content::Html)
                }
                Kind::Files => {
                    let Some((_mime, bytes)) =
                        wl_clipboard::read_clipboard(FILES_MIMES).map_err(map_wl_error)?
                    else {
                        return Err(Error::ContentNotAvailable);
                    };
                    let paths = parse_uri_list_bytes(&bytes);
                    if paths.is_empty() {
                        Err(Error::ContentNotAvailable)
                    } else {
                        Ok(Content::Files(paths))
                    }
                }
                #[cfg(feature = "image")]
                Kind::Image => {
                    let Some((_mime, bytes)) =
                        wl_clipboard::read_clipboard(IMAGE_MIMES).map_err(map_wl_error)?
                    else {
                        return Err(Error::ContentNotAvailable);
                    };
                    decode_image_bytes(&bytes).map(Content::Image)
                }
                kind => {
                    log::warn!("unsupported clipboard kind: {kind:?}");
                    Err(Error::ContentNotAvailable)
                }
            }
        }

        pub(super) fn write(content: &Content) -> Result<(), Error> {
            let entries: Vec<(String, Vec<u8>)> = match content {
                Content::Text(text) => {
                    let bytes = text.as_bytes().to_vec();
                    vec![
                        ("text/plain;charset=utf-8".to_string(), bytes.clone()),
                        ("text/plain".to_string(), bytes.clone()),
                        ("UTF8_STRING".to_string(), bytes),
                    ]
                }
                Content::Html(html) => {
                    let bytes = html.as_bytes().to_vec();
                    vec![
                        ("text/html".to_string(), bytes.clone()),
                        ("text/html;charset=utf-8".to_string(), bytes),
                    ]
                }
                Content::Files(files) => {
                    vec![(
                        "text/uri-list".to_string(),
                        wl_clipboard::format_uri_list(files),
                    )]
                }
                #[cfg(feature = "image")]
                Content::Image(image) => {
                    let png = encode_image_png(image)?;
                    vec![("image/png".to_string(), png)]
                }
                content => {
                    log::warn!("unsupported clipboard content: {content:?}");
                    return Err(Error::ClipboardUnavailable);
                }
            };

            wl_clipboard::write_clipboard(entries).map_err(map_wl_error)
        }

        fn map_wl_error(error: wl_clipboard::ClipboardError) -> Error {
            match error {
                wl_clipboard::ClipboardError::Unavailable
                | wl_clipboard::ClipboardError::NoSerial => Error::ClipboardUnavailable,
                wl_clipboard::ClipboardError::Io(description) => Error::Unknown {
                    description: Arc::new(description),
                },
            }
        }

        #[cfg(feature = "image")]
        fn decode_image_bytes(bytes: &[u8]) -> Result<crate::core::clipboard::Image, Error> {
            let decoded = image::load_from_memory(bytes).map_err(|_| Error::ConversionFailure)?;
            let rgba_img = decoded.to_rgba8();
            let size = crate::core::Size {
                width: rgba_img.width(),
                height: rgba_img.height(),
            };
            let rgba = crate::core::Bytes::from_owner(rgba_img.into_raw());
            Ok(crate::core::clipboard::Image { rgba, size })
        }

        #[cfg(feature = "image")]
        fn encode_image_png(img: &crate::core::clipboard::Image) -> Result<Vec<u8>, Error> {
            let Some(rgba_img) =
                image::RgbaImage::from_raw(img.size.width, img.size.height, img.rgba.to_vec())
            else {
                return Err(Error::ConversionFailure);
            };
            let mut out = std::io::Cursor::new(Vec::new());
            rgba_img
                .write_to(&mut out, image::ImageFormat::Png)
                .map_err(|_| Error::ConversionFailure)?;
            Ok(out.into_inner())
        }
    }

    #[cfg(any(
        test,
        all(
            feature = "wayland",
            any(
                target_os = "linux",
                target_os = "freebsd",
                target_os = "dragonfly",
                target_os = "openbsd",
                target_os = "netbsd"
            )
        )
    ))]
    fn decode_text_bytes(bytes: &[u8]) -> Result<String, Error> {
        String::from_utf8(bytes.to_vec()).map_err(|_| Error::ConversionFailure)
    }

    #[cfg(any(
        test,
        all(
            feature = "wayland",
            any(
                target_os = "linux",
                target_os = "freebsd",
                target_os = "dragonfly",
                target_os = "openbsd",
                target_os = "netbsd"
            )
        )
    ))]
    fn decode_html_bytes(bytes: &[u8]) -> Result<String, Error> {
        let text = if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
            let units: Vec<u16> = rest
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16(&units).map_err(|_| Error::ConversionFailure)?
        } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
            let units: Vec<u16> = rest
                .chunks_exact(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16(&units).map_err(|_| Error::ConversionFailure)?
        } else {
            String::from_utf8(bytes.to_vec()).map_err(|_| Error::ConversionFailure)?
        };
        Ok(text.trim_end_matches('\0').to_string())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn decodes_utf8_text() {
            assert_eq!(
                decode_text_bytes("Merhaba Wayland".as_bytes()),
                Ok("Merhaba Wayland".to_string())
            );
            assert_eq!(
                decode_text_bytes(&[0xFF, 0xFE, 0xFD]),
                Err(Error::ConversionFailure)
            );
        }

        #[test]
        fn decodes_html_utf8_and_utf16le_bom() {
            assert_eq!(
                decode_html_bytes(b"<b>Hello</b>\0"),
                Ok("<b>Hello</b>".to_string())
            );
            let mut utf16 = vec![0xFF, 0xFE];
            for unit in "<i>Hi</i>\0".encode_utf16() {
                utf16.extend_from_slice(&unit.to_le_bytes());
            }
            assert_eq!(decode_html_bytes(&utf16), Ok("<i>Hi</i>".to_string()));
        }
    }

    fn to_error(error: arboard::Error) -> Error {
        match error {
            arboard::Error::ContentNotAvailable => Error::ContentNotAvailable,
            arboard::Error::ClipboardNotSupported => Error::ClipboardUnavailable,
            arboard::Error::ClipboardOccupied => Error::ClipboardOccupied,
            arboard::Error::ConversionFailure => Error::ConversionFailure,
            arboard::Error::Unknown { description } => Error::Unknown {
                description: Arc::new(description),
            },
            error => Error::Unknown {
                description: Arc::new(error.to_string()),
            },
        }
    }
}

// TODO: Wasm and Android support
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
mod platform {
    use super::*;

    /// A buffer for short-term storage and transfer within and between
    /// applications.
    pub struct Clipboard;

    impl Clipboard {
        /// Creates a new [`Clipboard`] for the given window.
        pub fn new() -> Self {
            Self
        }

        /// Reads the current content of the [`Clipboard`] as text.
        pub fn read(&self, _kind: Kind, callback: impl FnOnce(Result<Content, Error>)) {
            callback(Err(Error::ClipboardUnavailable));
        }

        /// Writes the given text contents to the [`Clipboard`].
        pub fn write(&mut self, _content: Content, callback: impl FnOnce(Result<(), Error>)) {
            callback(Err(Error::ClipboardUnavailable));
        }
    }
}
