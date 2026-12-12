//! ui_playermodel.c: the player model menu (a grid of model/skin icons).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const MODEL_BACK0: &CStr = c"menu/art/back_0";
const MODEL_BACK1: &CStr = c"menu/art/back_1";
const MODEL_SELECT: &CStr = c"menu/art/opponents_select";
const MODEL_SELECTED: &CStr = c"menu/art/opponents_selected";
const MODEL_FRAMEL: &CStr = c"menu/art/frame1_l";
const MODEL_FRAMER: &CStr = c"menu/art/frame1_r";
const MODEL_PORTS: &CStr = c"menu/art/player_models_ports";
const MODEL_ARROWS: &CStr = c"menu/art/gs_arrows_0";
const MODEL_ARROWSL: &CStr = c"menu/art/gs_arrows_l";
const MODEL_ARROWSR: &CStr = c"menu/art/gs_arrows_r";

const LOW_MEMORY: c_int = 5 * 1024 * 1024;

static playermodel_artlist: [&CStr; 10] = [
    MODEL_BACK0,
    MODEL_BACK1,
    MODEL_SELECT,
    MODEL_SELECTED,
    MODEL_FRAMEL,
    MODEL_FRAMER,
    MODEL_PORTS,
    MODEL_ARROWS,
    MODEL_ARROWSL,
    MODEL_ARROWSR,
];

const PLAYERGRID_COLS: c_int = 4;
const PLAYERGRID_ROWS: c_int = 4;
const MAX_MODELSPERPAGE: c_int = PLAYERGRID_ROWS * PLAYERGRID_COLS;

const MAX_PLAYERMODELS: c_int = 256;

const ID_PLAYERPIC0: c_int = 0;
const ID_PREVPAGE: c_int = 100;
const ID_NEXTPAGE: c_int = 101;
const ID_BACK: c_int = 102;

#[derive(Copy, Clone)]
pub struct playermodel_t {
    pub menu: menuframework_s,
    /// PlayerModel_MenuInit's playername, modelname and skinname
    names: [[c_char; 32]; 3],
    pics: [menubitmap_s; MAX_MODELSPERPAGE as usize],
    picbuttons: [menubitmap_s; MAX_MODELSPERPAGE as usize],
    framel: menubitmap_s,
    framer: menubitmap_s,
    ports: menubitmap_s,
    banner: menutext_s,
    back: menubitmap_s,
    player: menubitmap_s,
    arrows: menubitmap_s,
    left: menubitmap_s,
    right: menubitmap_s,
    modelname: menutext_s,
    skinname: menutext_s,
    playername: menutext_s,
    playerinfo: playerInfo_t,
    nummodels: c_int,
    modelnames: [[c_char; 128]; MAX_PLAYERMODELS as usize],
    modelpage: c_int,
    numpages: c_int,
    modelskin: [c_char; 64],
    selectedmodel: c_int,
}
q3zero::zeroable!(playermodel_t);
menu_items! { playermodel_t { pics: [Bitmap], picbuttons: [Bitmap], framel: Bitmap, framer: Bitmap, ports: Bitmap, banner: Text, back: Bitmap, player: Bitmap, arrows: Bitmap, left: Bitmap, right: Bitmap, modelname: Text, skinname: Text, playername: Text }
    /// ItemStr::Buf(0, n): the menu's playername, modelname and skinname texts; Buf(1, n): the name of model n
    fn buf(&self, a: u16, b: u16) -> CString {
        if a == 0 {
            cstr(&self.names[b as usize])
        } else {
            cstr(&self.modelnames[b as usize])
        }
    }
}

/// the offset of "models/players/" in a model's name
const PLAYERS_DIR_LEN: usize = 14;

/// the string from byte `off` of `s`
fn cstr_from(s: &CStr, off: usize) -> &CStr {
    CStr::from_bytes_with_nul(s.to_bytes_with_nul().get(off..).unwrap_or(&[0])).unwrap_or(c"")
}

/// where "icon_" is in `s` (the C's strstr)
fn find_icon(s: &CStr) -> Option<usize> {
    s.to_bytes().windows(5).position(|w| w == b"icon_")
}

/*
=================
PlayerModel_UpdateGrid
=================
*/
fn PlayerModel_UpdateGrid(s: &mut playermodel_t) {
    let mut j = s.modelpage.wrapping_mul(MAX_MODELSPERPAGE);
    for i in 0..(PLAYERGRID_ROWS * PLAYERGRID_COLS) as usize {
        if j < s.nummodels {
            // model/skin portrait
            s.pics[i].generic.name = ItemStr::Buf(1, j as u16);
            s.picbuttons[i].generic.flags &= !QMF_INACTIVE;
        } else {
            // dead slot
            s.pics[i].generic.name = ItemStr::None;
            s.picbuttons[i].generic.flags |= QMF_INACTIVE;
        }

        s.pics[i].generic.flags &= !QMF_HIGHLIGHT;
        s.pics[i].shader = 0;
        s.picbuttons[i].generic.flags |= QMF_PULSEIFFOCUS;
        j = j.wrapping_add(1);
    }

    if s.selectedmodel / MAX_MODELSPERPAGE == s.modelpage {
        // set selected model
        let i = (s.selectedmodel % MAX_MODELSPERPAGE) as usize;

        s.pics[i].generic.flags |= QMF_HIGHLIGHT;
        s.picbuttons[i].generic.flags &= !QMF_PULSEIFFOCUS;
    }

    if s.numpages > 1 {
        if s.modelpage > 0 {
            s.left.generic.flags &= !QMF_INACTIVE;
        } else {
            s.left.generic.flags |= QMF_INACTIVE;
        }

        if s.modelpage < s.numpages - 1 {
            s.right.generic.flags &= !QMF_INACTIVE;
        } else {
            s.right.generic.flags |= QMF_INACTIVE;
        }
    } else {
        // hide left/right markers
        s.left.generic.flags |= QMF_INACTIVE;
        s.right.generic.flags |= QMF_INACTIVE;
    }
}

/*
=================
PlayerModel_UpdateModel
=================
*/
fn PlayerModel_UpdateModel(ui: &mut Ui, s: &mut playermodel_t) {
    let mut viewangles: vec3_t = [0.0; 3];
    let moveangles: vec3_t;

    s.playerinfo = q3zero::zeroed();

    viewangles[YAW] = (180 - 30) as f32;
    viewangles[PITCH] = 0.0;
    viewangles[ROLL] = 0.0;
    moveangles = [0.0; 3]; // VectorClear

    UI_PlayerInfo_SetModel(&mut s.playerinfo, &cstr(&s.modelskin));
    UI_PlayerInfo_SetInfo(
        ui,
        &mut s.playerinfo,
        LEGS_IDLE as c_int,
        TORSO_STAND as c_int,
        &viewangles,
        &moveangles,
        WP_MACHINEGUN,
        qfalse,
    );
}

/*
=================
PlayerModel_SaveChanges
=================
*/
fn PlayerModel_SaveChanges(s: &mut playermodel_t) {
    let skin = cstr(&s.modelskin);
    trap_Cvar_Set(c"model", &skin);
    trap_Cvar_Set(c"headmodel", &skin);
    trap_Cvar_Set(c"team_model", &skin);
    trap_Cvar_Set(c"team_headmodel", &skin);
}

/*
=================
PlayerModel_MenuEvent
=================
*/
fn PlayerModel_MenuEvent(ui: &mut Ui, m: &mut dyn MenuItems, id: ItemId, event: c_int) {
    let s = m.state::<playermodel_t>();
    if event != QM_ACTIVATED {
        return;
    }

    match s.item(id).common().id {
        ID_PREVPAGE => {
            if s.modelpage > 0 {
                s.modelpage -= 1;
                PlayerModel_UpdateGrid(s);
            }
        }

        ID_NEXTPAGE => {
            if s.modelpage < s.numpages - 1 {
                s.modelpage += 1;
                PlayerModel_UpdateGrid(s);
            }
        }

        ID_BACK => {
            PlayerModel_SaveChanges(s);
            UI_PopMenu(ui);
        }
        _ => {}
    }
}

/*
=================
PlayerModel_MenuKey
=================
*/
fn PlayerModel_MenuKey(ui: &mut Ui, m: &mut dyn MenuItems, key: c_int) -> sfxHandle_t {
    // the id of the item at the cursor less ID_PLAYERPIC0 (the C's null item would fault: none is -1)
    let picnum = {
        let s = m.state::<playermodel_t>();
        match Menu_ItemAtCursor(&s.menu) {
            Some(item) => s.item(item).common().id - ID_PLAYERPIC0,
            None => -1,
        }
    };

    match key as keyNum_t {
        K_KP_LEFTARROW | K_LEFTARROW => {
            if (0..=15).contains(&picnum) {
                if picnum > 0 {
                    let cursor = m.frame().cursor;
                    Menu_SetCursor(ui, m, cursor - 1);
                    return ui.qm.menu_move_sound;
                } else if m.state::<playermodel_t>().modelpage > 0 {
                    m.state::<playermodel_t>().modelpage -= 1;
                    let cursor = m.frame().cursor;
                    Menu_SetCursor(ui, m, cursor + 15);
                    PlayerModel_UpdateGrid(m.state::<playermodel_t>());
                    return ui.qm.menu_move_sound;
                } else {
                    return ui.qm.menu_buzz_sound;
                }
            }
        }

        K_KP_RIGHTARROW | K_RIGHTARROW => {
            if (0..=15).contains(&picnum) {
                let (modelpage, numpages, nummodels) = {
                    let s = m.state::<playermodel_t>();
                    (s.modelpage, s.numpages, s.nummodels)
                };
                if picnum < 15 && modelpage * MAX_MODELSPERPAGE + picnum + 1 < nummodels {
                    let cursor = m.frame().cursor;
                    Menu_SetCursor(ui, m, cursor + 1);
                    return ui.qm.menu_move_sound;
                } else if picnum == 15 && modelpage < numpages - 1 {
                    m.state::<playermodel_t>().modelpage += 1;
                    let cursor = m.frame().cursor;
                    Menu_SetCursor(ui, m, cursor - 15);
                    PlayerModel_UpdateGrid(m.state::<playermodel_t>());
                    return ui.qm.menu_move_sound;
                } else {
                    return ui.qm.menu_buzz_sound;
                }
            }
        }

        K_MOUSE2 | K_ESCAPE => {
            PlayerModel_SaveChanges(m.state::<playermodel_t>());
        }
        _ => {}
    }

    Menu_DefaultKey(ui, m, key)
}

/// Splits `models/players/<model>/icon_<skin>` (`buff`, past "models/players/") at `pdest`, where
/// the "icon_" is: the model and skin names into the menu's texts, upper case.
fn PlayerModel_SetNames(names: &mut [[c_char; 32]; 3], buff: &CStr, pdest: usize) {
    // seperate the model name
    let mut maxlen = pdest as c_int;
    if maxlen > 16 {
        maxlen = 16;
    }
    Q_strncpyz(&mut names[1][..maxlen as usize], buff);
    Q_strupr(&mut names[1]);

    // seperate the skin name
    let skin = cstr_from(buff, pdest + 5);
    maxlen = skin.count_bytes() as c_int + 1;
    if maxlen > 16 {
        maxlen = 16;
    }
    Q_strncpyz(&mut names[2][..maxlen as usize], skin);
    Q_strupr(&mut names[2]);
}

/// The model/skin name of `buff` without its "icon_", into `modelskin`. The C's does not check
/// its 64 characters; a longer one is cut.
fn PlayerModel_SkinName(modelskin: &mut [c_char; 64], buff: &CStr, pdest: usize) {
    Q_strncpyz(&mut modelskin[..(pdest + 1).min(64)], buff);
    Q_strcat(modelskin, cstr_from(buff, pdest + 5));
}

/*
=================
PlayerModel_PicEvent
=================
*/
fn PlayerModel_PicEvent(ui: &mut Ui, m: &mut dyn MenuItems, item: ItemId, event: c_int) {
    let s = m.state::<playermodel_t>();
    if event != QM_ACTIVATED {
        return;
    }

    for i in 0..(PLAYERGRID_ROWS * PLAYERGRID_COLS) as usize {
        // reset
        s.pics[i].generic.flags &= !QMF_HIGHLIGHT;
        s.picbuttons[i].generic.flags |= QMF_PULSEIFFOCUS;
    }

    // set selected
    let i = s.item(item).common().id - ID_PLAYERPIC0;
    s.pics[i as usize].generic.flags |= QMF_HIGHLIGHT;
    s.picbuttons[i as usize].generic.flags &= !QMF_PULSEIFFOCUS;

    // get model and strip icon_
    let modelnum = s.modelpage * MAX_MODELSPERPAGE + i;
    let name = cstr(&s.modelnames[modelnum as usize]);
    let buffptr = cstr_from(&name, PLAYERS_DIR_LEN);
    if let Some(pdest) = find_icon(buffptr) {
        // track the whole model/skin name
        PlayerModel_SkinName(&mut s.modelskin, buffptr, pdest);

        PlayerModel_SetNames(&mut s.names, buffptr, pdest);

        s.selectedmodel = modelnum;

        if trap_MemoryRemaining() > LOW_MEMORY {
            PlayerModel_UpdateModel(ui, s);
        }
    }
}

/*
=================
PlayerModel_DrawPlayer
=================
*/
fn PlayerModel_DrawPlayer(ui: &mut Ui, m: &mut dyn MenuItems, self_: ItemId) {
    let s_playermodel = m.state::<playermodel_t>();
    let b = *s_playermodel.item(self_).bitmap();

    if trap_MemoryRemaining() <= LOW_MEMORY {
        UI_DrawProportionalString(ui, b.generic.x, b.generic.y + b.height / 2, c"LOW MEMORY", UI_LEFT, &color_red);
        return;
    }

    let time = ui.uis.realtime / 2;
    UI_DrawPlayer(
        ui,
        b.generic.x as f32,
        b.generic.y as f32,
        b.width as f32,
        b.height as f32,
        &mut s_playermodel.playerinfo,
        time,
    );
}

/*
=================
PlayerModel_BuildList
=================
*/
fn PlayerModel_BuildList(s: &mut playermodel_t) {
    let mut dirlist = [0 as c_char; 2048];
    let mut filelist = [0 as c_char; 2048];
    let mut skinname = [0 as c_char; 64];

    let precache: qboolean = c_ftoi(trap_Cvar_VariableValue(c"com_buildscript")) as qboolean;

    s.modelpage = 0;
    s.nummodels = 0;

    // iterate directory of all player models
    let numdirs = trap_FS_GetFileList(c"models/players", c"/", &mut dirlist[..2048]);
    let mut dirptr = 0usize;
    let mut i = 0;
    while i < numdirs && s.nummodels < MAX_PLAYERMODELS {
        let dirlen = cstr(dirlist.get(dirptr..).unwrap_or(&[])).count_bytes();

        if dirlen != 0 && dirlist[dirptr + dirlen - 1] == b'/' as c_char {
            dirlist[dirptr + dirlen - 1] = 0;
        }

        let dir = cstr(dirlist.get(dirptr..).unwrap_or(&[]));
        if dir != c"." && dir != c".." {
            // iterate all skin files in directory
            let numfiles = trap_FS_GetFileList(&va!(c"models/players/%s", dir), c"tga", &mut filelist[..2048]);
            let mut fileptr = 0usize;
            let mut j = 0;
            while j < numfiles && s.nummodels < MAX_PLAYERMODELS {
                let file = cstr(filelist.get(fileptr..).unwrap_or(&[]));
                let filelen = file.count_bytes();

                COM_StripExtension(&file, &mut skinname);

                // look for icon_????
                if Q_stricmpn(&cstr(&skinname), c"icon_", 5) == 0 {
                    let n = s.nummodels as usize;
                    s.nummodels += 1;
                    com_sprintf!(&mut s.modelnames[n], c"models/players/%s/%s", dir, skinname);
                    //if (s_playermodel.nummodels >= MAX_PLAYERMODELS)
                    //	return;
                }

                if precache != 0 {
                    trap_S_RegisterSound(&va!(c"sound/player/announce/%s_wins.wav", skinname), false);
                }

                j += 1;
                fileptr += filelen + 1;
            }
        }

        i += 1;
        dirptr += dirlen + 1;
    }

    //APSFIXME - Degenerate no models case

    s.numpages = s.nummodels / MAX_MODELSPERPAGE;
    if s.nummodels % MAX_MODELSPERPAGE != 0 {
        s.numpages += 1;
    }
}

/*
=================
PlayerModel_SetMenuItems
=================
*/
fn PlayerModel_SetMenuItems(s: &mut playermodel_t) {
    let mut modelskin = [0 as c_char; 64];

    // name
    trap_Cvar_VariableStringBuffer(c"name", &mut s.names[0][..16]);
    Q_CleanStr(&mut s.names[0]);

    // model
    trap_Cvar_VariableStringBuffer(c"model", &mut s.modelskin[..64]);

    // find model in our list
    for i in 0..s.nummodels {
        // strip icon_
        let name = cstr(&s.modelnames[i as usize]);
        let buffptr = cstr_from(&name, PLAYERS_DIR_LEN);
        let pdest = match find_icon(buffptr) {
            Some(pdest) => {
                PlayerModel_SkinName(&mut modelskin, buffptr, pdest);
                pdest
            }
            None => continue,
        };

        if Q_stricmp(&cstr(&s.modelskin), &cstr(&modelskin)) == 0 {
            // found pic, set selection here
            s.selectedmodel = i;
            s.modelpage = i / MAX_MODELSPERPAGE;

            PlayerModel_SetNames(&mut s.names, buffptr, pdest);
            break;
        }
    }
}

/*
=================
PlayerModel_MenuInit
=================
*/
fn PlayerModel_MenuInit(ui: &mut Ui) -> Box<playermodel_t> {
    // zero set all our globals
    let mut s_playermodel: Box<playermodel_t> = Box::new(q3zero::zeroed());
    let s = &mut *s_playermodel;

    PlayerModel_Cache(s);

    s.menu.key = Some(PlayerModel_MenuKey);
    s.menu.wrapAround = qtrue;
    s.menu.fullscreen = qtrue;

    s.banner.generic.type_ = MTYPE_BTEXT;
    s.banner.generic.x = 320;
    s.banner.generic.y = 16;
    s.banner.string = ItemStr::Static(c"PLAYER MODEL");
    s.banner.color = Some(&color_white);
    s.banner.style = UI_CENTER;

    s.framel.generic.type_ = MTYPE_BITMAP;
    s.framel.generic.name = ItemStr::Static(MODEL_FRAMEL);
    s.framel.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    s.framel.generic.x = 0;
    s.framel.generic.y = 78;
    s.framel.width = 256;
    s.framel.height = 329;

    s.framer.generic.type_ = MTYPE_BITMAP;
    s.framer.generic.name = ItemStr::Static(MODEL_FRAMER);
    s.framer.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    s.framer.generic.x = 376;
    s.framer.generic.y = 76;
    s.framer.width = 256;
    s.framer.height = 334;

    s.ports.generic.type_ = MTYPE_BITMAP;
    s.ports.generic.name = ItemStr::Static(MODEL_PORTS);
    s.ports.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    s.ports.generic.x = 50;
    s.ports.generic.y = 59;
    s.ports.width = 274;
    s.ports.height = 274;

    let mut y = 59;
    let mut k = 0usize;
    for _ in 0..PLAYERGRID_ROWS {
        let mut x = 50;
        for _ in 0..PLAYERGRID_COLS {
            let p = &mut s.pics[k];
            p.generic.type_ = MTYPE_BITMAP;
            p.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
            p.generic.x = x;
            p.generic.y = y;
            p.width = 64;
            p.height = 64;
            p.focuspic = Some(MODEL_SELECTED);
            p.focuscolor = Some(&colorRed);

            let b = &mut s.picbuttons[k];
            b.generic.type_ = MTYPE_BITMAP;
            b.generic.flags = QMF_LEFT_JUSTIFY | QMF_NODEFAULTINIT | QMF_PULSEIFFOCUS;
            b.generic.id = ID_PLAYERPIC0 + k as c_int;
            b.generic.callback = Some(PlayerModel_PicEvent);
            b.generic.x = x - 16;
            b.generic.y = y - 16;
            b.generic.left = x;
            b.generic.top = y;
            b.generic.right = x + 64;
            b.generic.bottom = y + 64;
            b.width = 128;
            b.height = 128;
            b.focuspic = Some(MODEL_SELECT);
            b.focuscolor = Some(&colorRed);

            x += 64 + 6;
            k += 1;
        }
        y += 64 + 6;
    }

    s.playername.generic.type_ = MTYPE_PTEXT;
    s.playername.generic.flags = QMF_CENTER_JUSTIFY | QMF_INACTIVE;
    s.playername.generic.x = 320;
    s.playername.generic.y = 440;
    s.playername.string = ItemStr::Buf(0, 0);
    s.playername.style = UI_CENTER;
    s.playername.color = Some(&text_color_normal);

    s.modelname.generic.type_ = MTYPE_PTEXT;
    s.modelname.generic.flags = QMF_CENTER_JUSTIFY | QMF_INACTIVE;
    s.modelname.generic.x = 497;
    s.modelname.generic.y = 54;
    s.modelname.string = ItemStr::Buf(0, 1);
    s.modelname.style = UI_CENTER;
    s.modelname.color = Some(&text_color_normal);

    s.skinname.generic.type_ = MTYPE_PTEXT;
    s.skinname.generic.flags = QMF_CENTER_JUSTIFY | QMF_INACTIVE;
    s.skinname.generic.x = 497;
    s.skinname.generic.y = 394;
    s.skinname.string = ItemStr::Buf(0, 2);
    s.skinname.style = UI_CENTER;
    s.skinname.color = Some(&text_color_normal);

    s.player.generic.type_ = MTYPE_BITMAP;
    s.player.generic.flags = QMF_INACTIVE;
    s.player.generic.ownerdraw = Some(PlayerModel_DrawPlayer);
    s.player.generic.x = 400;
    s.player.generic.y = -40;
    s.player.width = 32 * 10;
    s.player.height = 56 * 10;

    s.arrows.generic.type_ = MTYPE_BITMAP;
    s.arrows.generic.name = ItemStr::Static(MODEL_ARROWS);
    s.arrows.generic.flags = QMF_INACTIVE;
    s.arrows.generic.x = 125;
    s.arrows.generic.y = 340;
    s.arrows.width = 128;
    s.arrows.height = 32;

    s.left.generic.type_ = MTYPE_BITMAP;
    s.left.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.left.generic.callback = Some(PlayerModel_MenuEvent);
    s.left.generic.id = ID_PREVPAGE;
    s.left.generic.x = 125;
    s.left.generic.y = 340;
    s.left.width = 64;
    s.left.height = 32;
    s.left.focuspic = Some(MODEL_ARROWSL);

    s.right.generic.type_ = MTYPE_BITMAP;
    s.right.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.right.generic.callback = Some(PlayerModel_MenuEvent);
    s.right.generic.id = ID_NEXTPAGE;
    s.right.generic.x = 125 + 61;
    s.right.generic.y = 340;
    s.right.width = 64;
    s.right.height = 32;
    s.right.focuspic = Some(MODEL_ARROWSR);

    s.back.generic.type_ = MTYPE_BITMAP;
    s.back.generic.name = ItemStr::Static(MODEL_BACK0);
    s.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.back.generic.callback = Some(PlayerModel_MenuEvent);
    s.back.generic.id = ID_BACK;
    s.back.generic.x = 0;
    s.back.generic.y = 480 - 64;
    s.back.width = 128;
    s.back.height = 64;
    s.back.focuspic = Some(MODEL_BACK1);

    Menu_AddItem(s, playermodel_t::banner);
    Menu_AddItem(s, playermodel_t::framel);
    Menu_AddItem(s, playermodel_t::framer);
    Menu_AddItem(s, playermodel_t::ports);
    Menu_AddItem(s, playermodel_t::playername);
    Menu_AddItem(s, playermodel_t::modelname);
    Menu_AddItem(s, playermodel_t::skinname);

    for i in 0..MAX_MODELSPERPAGE as usize {
        Menu_AddItem(s, playermodel_t::pics.at(i));
        Menu_AddItem(s, playermodel_t::picbuttons.at(i));
    }

    Menu_AddItem(s, playermodel_t::player);
    Menu_AddItem(s, playermodel_t::arrows);
    Menu_AddItem(s, playermodel_t::left);
    Menu_AddItem(s, playermodel_t::right);
    Menu_AddItem(s, playermodel_t::back);

    // find all available models
    //	PlayerModel_BuildList();

    // set initial states
    PlayerModel_SetMenuItems(s);

    // update user interface
    PlayerModel_UpdateGrid(s);
    PlayerModel_UpdateModel(ui, s);

    s_playermodel
}

/*
=================
PlayerModel_Cache
=================
*/
pub fn PlayerModel_Cache(s_playermodel: &mut playermodel_t) {
    for art in &playermodel_artlist {
        trap_R_RegisterShaderNoMip(art);
    }

    PlayerModel_BuildList(s_playermodel);
    for i in 0..s_playermodel.nummodels as usize {
        trap_R_RegisterShaderNoMip(&cstr(&s_playermodel.modelnames[i]));
    }
}

pub fn UI_PlayerModelMenu(ui: &mut Ui) {
    let s_playermodel = PlayerModel_MenuInit(ui);

    let sel = s_playermodel.selectedmodel % MAX_MODELSPERPAGE;
    UI_PushMenu(ui, Menu::from(s_playermodel));

    ui.with_top(|ui, m| Menu_SetCursorToItem(ui, m, playermodel_t::pics.at(sel as usize)));
}
