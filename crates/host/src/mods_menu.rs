//! «Mods» in the main menu, below «Settings»: turns the mods of the `mods` folder and the plugins
//! of `Data` on and off and changes their order, with the menu's own list, buttons and sounds.
//!
//! A fix of the `fixes` preset ([`crate::fixes`]): **not 1:1 with FalloutNV.exe**; in the
//! `vanilla` preset nothing here runs. The page is `crates/menu-mods`; without
//! `mods_carpeta::instalar` (only the Switch host calls it) the menu stays as it was.

use crate::fixes::Fix;
use engine::prelude::*;
use engine::units::fallout_interface::startmenu::{
    start_menu_choose_settings, start_menu_create_menu_elements, start_menu_do_click,
    start_menu_do_idle, StartMenu,
};

/// The row in [`crate::fixes::FIXES`]. `install` also registers [`menu_mods::ABRIR`], the new
/// option's own function: outside the exe's image, so it is not an address of the game's.
pub const FIX: Fix = Fix {
    name: "Mods in the main menu",
    env: "NV_MODS_MENU",
    addresses: &[0x007c_c6e0, 0x007c_e9b0, 0x007c_f9a0, 0x007d_0700],
    summary: "the main menu gets a Mods page, below Settings, where the mods and plugins are \
              turned on and off and put in order, from the next start on",
    install,
};

fn install(e: &mut Engine) {
    let (at, f) = engine::entry!(0x007c_c6e0, create_menu_elements());
    e.register(at, f);
    let (at, f) = engine::entry!(0x007c_e9b0, do_click(Ptr<StartMenu>, i32, Ptr));
    e.register(at, f);
    let (at, f) = engine::entry!(0x007c_f9a0, do_idle(Ptr<StartMenu>));
    e.register(at, f);
    let (at, f) = engine::entry!(0x007d_0700, choose_settings());
    e.register(at, f);
    if !e.is_registered(menu_mods::ABRIR) {
        let (_, f) = engine::entry!(0x7ff0_0d50, open_mods());
        e.register(menu_mods::ABRIR, f);
    }
}

fn create_menu_elements(e: &mut Engine) {
    start_menu_create_menu_elements(e);
    menu_mods::agregar_opcion(e);
}

fn do_click(e: &mut Engine, this: Ptr<StartMenu>, code: i32, tile: Ptr) {
    if !menu_mods::clic(e, this.addr(), code, tile.addr()) {
        start_menu_do_click(e, this, code, tile);
    }
}

fn do_idle(e: &mut Engine, this: Ptr<StartMenu>) {
    start_menu_do_idle(e, this);
    menu_mods::cuadro(e);
}

fn choose_settings(e: &mut Engine) {
    if !menu_mods::volver(e) {
        start_menu_choose_settings(e);
    }
}

fn open_mods(e: &mut Engine) {
    menu_mods::abrir(e);
}
