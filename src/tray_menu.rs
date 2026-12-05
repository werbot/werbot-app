use tao::event_loop::EventLoopProxy;
use tray_icon::menu::{
    CheckMenuItem, ContextMenu, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem,
};

use crate::app::UserEvent;

const LIGHTWEIGHT_ID: &str = "werbot.tray.lightweight";
const OPEN_ID: &str = "werbot.tray.open";
const TRAY_QUIT_ID: &str = "werbot.tray.quit";
pub const APP_QUIT_ID: &str = "werbot.quit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    ToggleLightweight,
    OpenMain,
    Quit,
}

pub struct TrayMenu {
    menu: Menu,
    lightweight: CheckMenuItem,
}

impl TrayMenu {
    pub fn new(lightweight: bool) -> Result<Self, String> {
        let toggle =
            CheckMenuItem::with_id(LIGHTWEIGHT_ID, "Lightweight mode", true, lightweight, None);
        let open = MenuItem::with_id(OPEN_ID, "Open main window", true, None);
        let quit = MenuItem::with_id(TRAY_QUIT_ID, "Quit Werbot", true, None);
        let menu = Menu::with_items(&[&toggle, &PredefinedMenuItem::separator(), &open, &quit])
            .map_err(|err| err.to_string())?;
        Ok(Self {
            menu,
            lightweight: toggle,
        })
    }

    pub fn context(&self) -> Box<dyn ContextMenu> {
        Box::new(self.menu.clone())
    }

    pub fn set_lightweight(&self, checked: bool) {
        self.lightweight.set_checked(checked);
    }
}

pub fn action_for(id: &MenuId) -> Option<MenuAction> {
    match id.as_ref() {
        LIGHTWEIGHT_ID => Some(MenuAction::ToggleLightweight),
        OPEN_ID => Some(MenuAction::OpenMain),
        TRAY_QUIT_ID | APP_QUIT_ID => Some(MenuAction::Quit),
        _ => None,
    }
}

pub fn install_handler(proxy: EventLoopProxy<UserEvent>) {
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if let Some(action) = action_for(event.id()) {
            let _ = proxy.send_event(UserEvent::Menu(action));
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_menu_ids() {
        assert_eq!(
            action_for(&MenuId::new("werbot.tray.lightweight")),
            Some(MenuAction::ToggleLightweight)
        );
        assert_eq!(
            action_for(&MenuId::new("werbot.tray.open")),
            Some(MenuAction::OpenMain)
        );
        assert_eq!(
            action_for(&MenuId::new("werbot.tray.quit")),
            Some(MenuAction::Quit)
        );
        assert_eq!(
            action_for(&MenuId::new("werbot.quit")),
            Some(MenuAction::Quit)
        );
        assert_eq!(action_for(&MenuId::new("other")), None);
    }
}
