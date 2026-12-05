use tray_icon::menu::{
    Menu, MenuItem, PredefinedMenuItem, Submenu,
    accelerator::Accelerator,
    accelerator::{Code, Modifiers},
};

use crate::tray_menu::APP_QUIT_ID;

pub fn install() -> Result<Menu, String> {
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
                APP_QUIT_ID,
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
    Ok(menu)
}
