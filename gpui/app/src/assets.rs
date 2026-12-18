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
            "badge-t1.svg" => include_bytes!("../assets/svg/badge-t1.svg"),
            "badge-t2.svg" => include_bytes!("../assets/svg/badge-t2.svg"),
            "badge-t3.svg" => include_bytes!("../assets/svg/badge-t3.svg"),
            "badge-t4.svg" => include_bytes!("../assets/svg/badge-t4.svg"),
            "badge-ring.svg" => include_bytes!("../assets/svg/badge-ring.svg"),
            "badge-flame.svg" => include_bytes!("../assets/svg/badge-flame.svg"),
            "badge-flame2.svg" => include_bytes!("../assets/svg/badge-flame2.svg"),
            "evb-season2.svg" => include_bytes!("../assets/svg/evb-season2.svg"),
            "badge-locked.svg" => include_bytes!("../assets/svg/badge-locked.svg"),
            "evb-event.svg" => include_bytes!("../assets/svg/evb-event.svg"),
            "evb-award.svg" => include_bytes!("../assets/svg/evb-award.svg"),
            "evb-verified.svg" => include_bytes!("../assets/svg/evb-verified.svg"),
            "evb-fame.svg" => include_bytes!("../assets/svg/evb-fame.svg"),
            "evb-season.svg" => include_bytes!("../assets/svg/evb-season.svg"),
            "snowman-mascot.svg" => include_bytes!("../assets/svg/snowman-mascot.svg"),
            _ => return Ok(None),
        };
        Ok(Some(Cow::Borrowed(bytes)))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![
            "logo.svg".into(), "win-min.svg".into(), "win-max.svg".into(), "win-close.svg".into(),
            "badge-t1.svg".into(), "badge-t2.svg".into(), "badge-t3.svg".into(), "badge-t4.svg".into(), "badge-locked.svg".into(),
            "evb-event.svg".into(), "evb-award.svg".into(), "evb-verified.svg".into(), "evb-fame.svg".into(), "evb-season.svg".into(), "evb-season2.svg".into(),
            "badge-ring.svg".into(), "badge-flame.svg".into(), "badge-flame2.svg".into(),
            "snowman-mascot.svg".into(),
        ])
    }
}
