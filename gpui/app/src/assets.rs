//! The pictures the window draws as vectors (`svg().path(..)`), built into the binary: the
//! logo and the window buttons, as renderer/index.html draws them inline.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: &'static [u8] = match path {
            "logo.svg" => include_bytes!("../assets/svg/logo.svg"),
            "win-min.svg" => include_bytes!("../assets/svg/win-min.svg"),
            "win-max.svg" => include_bytes!("../assets/svg/win-max.svg"),
            "win-close.svg" => include_bytes!("../assets/svg/win-close.svg"),
            _ => return Ok(None),
        };
        Ok(Some(Cow::Borrowed(bytes)))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec!["logo.svg".into(), "win-min.svg".into(), "win-max.svg".into(), "win-close.svg".into()])
    }
}
