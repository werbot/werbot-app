use tao::event_loop::EventLoopProxy;
use tray_icon::menu::{
    Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
    accelerator::Accelerator,
    accelerator::{Code, Modifiers},
};

use crate::app::UserEvent;

const QUIT_ID: &str = "werbot.quit";

pub fn install(proxy: EventLoopProxy<UserEvent>) -> Result<Menu, String> {
    let app = Submenu::with_items(
        "Werbot",
        true,
        &[
            &PredefinedMenuItem::about(Some("About Werbot"), None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(Some("Hide Werbot")),
            &PredefinedMenuItem::hide_others(Some("Hide Others")),
            &PredefinedMenuItem::show_all(Some("Show All")),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(
                QUIT_ID,
                "Quit Werbot",
                true,
                Some(Accelerator::new(Modifiers::META, Code::KeyQ)),
            ),
        ],
    )
    .map_err(|err| err.to_string())?;
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(Some("Undo")),
            &PredefinedMenuItem::redo(Some("Redo")),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::cut(Some("Cut")),
            &PredefinedMenuItem::copy(Some("Copy")),
            &PredefinedMenuItem::paste(Some("Paste")),
            &PredefinedMenuItem::select_all(Some("Select All")),
        ],
    )
    .map_err(|err| err.to_string())?;
    let menu = Menu::with_items(&[&app, &edit]).map_err(|err| err.to_string())?;

    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if event.id() == QUIT_ID {
            let _ = proxy.send_event(UserEvent::Quit);
        }
    }));
    Ok(menu)
}
