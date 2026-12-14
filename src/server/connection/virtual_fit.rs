//! Temporary window following is separate from persistent manual mode changes.
use base::message_proto::{DisplayInfo, VirtualDisplayFit};

#[cfg(windows)]
use super::{
    display_service, log, privacy_mode, video_service, virtual_display_manager as idd,
    AuthConnType, Connection, VideoSource, AUTHED_CONNS,
};

type Mode = (i32, i32);

pub(super) struct Applied {
    id: i32,
    pub(super) name: String,
    before: Mode,
    last: Mode,
}

impl Applied {
    fn can_restore(&self, display: &DisplayInfo, current: Mode) -> bool {
        self.id > 0
            && self.id == display.virtual_fit_id
            && self.name == display.name
            && display.online
            && current == self.last
            && self.before != current
    }
}

fn valid_request(request: &VirtualDisplayFit, cached: &DisplayInfo, live_name: &str) -> bool {
    request.display >= 0
        && request.fit_id > 0
        && request.fit_id == cached.virtual_fit_id
        && !live_name.is_empty()
        && cached.name == live_name
        && cached.online
        && (320..=8192).contains(&request.width)
        && (320..=8192).contains(&request.height)
        && i64::from(request.width) * i64::from(request.height) <= 33_177_600
}

// Amyuni implements a finite mode list. Choose against the live output, not the
// list from a previously selected monitor. Never rotate the desktop implicitly.
fn closest_mode((w, h): Mode, modes: impl Iterator<Item = Mode>) -> Option<Mode> {
    let score = |(x, y): Mode| {
        let dx = (x as f64 / w as f64).ln();
        let dy = (y as f64 / h as f64).ln();
        3.0 * (dx - dy).abs() + (dx + dy).abs() / 2.0
    };
    modes
        .filter(|&(x, y)| {
            (320..=8192).contains(&x)
                && (320..=8192).contains(&y)
                && i64::from(x) * i64::from(y) <= 33_177_600
                && (x - y).signum() * (w - h).signum() >= 0
        })
        .min_by(|a, b| score(*a).total_cmp(&score(*b)))
}

#[cfg(windows)]
fn set_mode(name: &str, (w, h): Mode) -> bool {
    if idd::is_amyuni_idd() {
        match crate::platform::windows::set_temporary_virtual_mode(name, w as _, h as _) {
            Ok(()) => true,
            Err(e) => {
                hbb_common::throttled_log!(
                    std::time::Duration::from_secs(5),
                    warn,
                    "Virtual mode change failed: {e}"
                );
                false
            }
        }
    } else {
        idd::rustdesk_idd::change_resolution_if_is_virtual_display(name, w as _, h as _)
            == Some(true)
    }
}

#[cfg(windows)]
impl Connection<'_> {
    fn sole_remote_viewer(&self) -> bool {
        !AUTHED_CONNS
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.conn_type == AuthConnType::Remote && c.conn_id != self.inner.id)
    }

    pub(super) fn restore_virtual_fit(&mut self) {
        let Some(applied) = self.virtual_fit.take() else {
            return;
        };
        if !self.sole_remote_viewer() || privacy_mode::is_in_privacy_mode() {
            return;
        }
        let Some(display) = display_service::get_sync_displays()
            .into_iter()
            .find(|d| d.virtual_fit_id == applied.id)
        else {
            return;
        };
        let Ok(current) = crate::platform::current_resolution(&applied.name) else {
            return;
        };
        if applied.can_restore(&display, (current.width, current.height))
            && idd::fit_device_names().contains(&applied.name)
            && !set_mode(&applied.name, applied.before)
        {
            log::debug!("Could not restore virtual display mode");
        }
    }

    pub(super) fn handle_virtual_fit(&mut self, request: VirtualDisplayFit) {
        if !self.authorized || !self.is_authed_remote_conn() {
            return;
        }
        if request.restore {
            if self
                .virtual_fit
                .as_ref()
                .is_some_and(|mode| mode.id == request.fit_id)
            {
                self.restore_virtual_fit();
            }
            return;
        }
        let Ok(index) = usize::try_from(request.display) else {
            return;
        };
        if !self.keyboard
            || self.view_camera
            || self.multi_ui_session
            || self.closed
            || self.privacy_preparation.is_some()
            || privacy_mode::is_in_privacy_mode()
            || !self.sole_remote_viewer()
        {
            return;
        }
        let service = video_service::get_service_name(VideoSource::Monitor, index);
        let Some(server) = self.server.upgrade() else {
            return;
        };
        if !server
            .read()
            .unwrap()
            .services
            .get(&service)
            .is_some_and(|s| s.is_subed(self.inner.id))
        {
            return;
        }
        let Some(display) = display_service::get_display_info(index) else {
            return;
        };
        if display.virtual_fit_id <= 0 || display.virtual_fit_id != request.fit_id {
            return;
        }
        let Ok(displays) = scrap::Display::all() else {
            return;
        };
        let Some(live) = displays.get(index) else {
            return;
        };
        let name = live.name();
        if !live.is_online()
            || !valid_request(&request, &display, &name)
            || !idd::fit_device_names().contains(&name)
        {
            return;
        }
        if self
            .virtual_fit
            .as_ref()
            .is_some_and(|a| a.id != request.fit_id)
        {
            self.restore_virtual_fit();
        }
        let Ok(current) = crate::platform::current_resolution(&name) else {
            return;
        };
        let before = (current.width, current.height);
        if before.0 <= 0 || before.1 <= 0 {
            return;
        }
        let mut target = (request.width, request.height);
        if idd::is_amyuni_idd() {
            let modes = crate::platform::resolutions(&name);
            let Some(mode) = closest_mode(target, modes.iter().map(|m| (m.width, m.height))) else {
                return;
            };
            target = mode;
        }
        // A change outside this session takes precedence over our saved geometry.
        if self.virtual_fit.as_ref().is_some_and(|a| a.last != before) {
            return;
        }
        if before == target {
            return;
        }
        if set_mode(&name, target) {
            let applied = self.virtual_fit.get_or_insert(Applied {
                id: request.fit_id,
                name,
                before,
                last: target,
            });
            applied.last = target;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_physical_replaced_or_malformed_targets() {
        let mut d = DisplayInfo {
            virtual_fit_id: 4,
            name: "V".into(),
            online: true,
            ..Default::default()
        };
        let mut r = VirtualDisplayFit {
            fit_id: 4,
            width: 3024,
            height: 1964,
            ..Default::default()
        };
        assert!(valid_request(&r, &d, "V"));
        assert!(!valid_request(&r, &d, "P"));
        r.width = i32::MAX;
        assert!(!valid_request(&r, &d, "V"));
        r.width = 3024;
        d.virtual_fit_id = 0;
        assert!(!valid_request(&r, &d, "V"));
        r.fit_id = 0;
        assert!(!valid_request(&r, &d, "V"));
    }
    #[test]
    fn restore_only_our_last_change_on_the_same_output() {
        let mut d = DisplayInfo {
            virtual_fit_id: 9,
            name: "V".into(),
            online: true,
            ..Default::default()
        };
        let applied = Applied {
            id: 9,
            name: "V".into(),
            before: (1920, 1080),
            last: (2560, 1600),
        };
        assert!(applied.can_restore(&d, (2560, 1600)));
        assert!(!applied.can_restore(&d, (1280, 720)));
        d.virtual_fit_id = 10;
        assert!(!applied.can_restore(&d, (2560, 1600)));
    }
    #[test]
    fn fixed_modes_prefer_aspect_without_implicit_rotation() {
        let modes = [
            (3840, 2160),
            (2560, 1600),
            (1920, 1080),
            (3440, 1440),
            (1080, 1920),
        ];
        for (target, expected) in [
            ((3024, 1964), (2560, 1600)),
            ((1920, 1080), (1920, 1080)),
            ((3300, 1400), (3440, 1440)),
            ((1100, 1950), (1080, 1920)),
        ] {
            assert_eq!(closest_mode(target, modes.into_iter()), Some(expected));
        }
        assert_eq!(closest_mode((1080, 1920), [(1920, 1080)].into_iter()), None);
    }
}
