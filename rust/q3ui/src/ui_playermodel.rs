//! ui_playermodel.c: the player model menu (a grid of model/skin icons).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

const MODEL_BACK0: *const c_char = c!("menu/art/back_0");
const MODEL_BACK1: *const c_char = c!("menu/art/back_1");
const MODEL_SELECT: *const c_char = c!("menu/art/opponents_select");
const MODEL_SELECTED: *const c_char = c!("menu/art/opponents_selected");
const MODEL_FRAMEL: *const c_char = c!("menu/art/frame1_l");
const MODEL_FRAMER: *const c_char = c!("menu/art/frame1_r");
const MODEL_PORTS: *const c_char = c!("menu/art/player_models_ports");
const MODEL_ARROWS: *const c_char = c!("menu/art/gs_arrows_0");
const MODEL_ARROWSL: *const c_char = c!("menu/art/gs_arrows_l");
const MODEL_ARROWSR: *const c_char = c!("menu/art/gs_arrows_r");

const LOW_MEMORY: c_int = 5 * 1024 * 1024;

#[used]
static playermodel_artlist: Table<[*mut c_char; 11]> = Table([
    MODEL_BACK0 as *mut c_char,
    MODEL_BACK1 as *mut c_char,
    MODEL_SELECT as *mut c_char,
    MODEL_SELECTED as *mut c_char,
    MODEL_FRAMEL as *mut c_char,
    MODEL_FRAMER as *mut c_char,
    MODEL_PORTS as *mut c_char,
    MODEL_ARROWS as *mut c_char,
    MODEL_ARROWSL as *mut c_char,
    MODEL_ARROWSR as *mut c_char,
    null_mut(),
]);

const PLAYERGRID_COLS: c_int = 4;
const PLAYERGRID_ROWS: c_int = 4;
const MAX_MODELSPERPAGE: c_int = PLAYERGRID_ROWS * PLAYERGRID_COLS;

const MAX_PLAYERMODELS: c_int = 256;

const ID_PLAYERPIC0: c_int = 0;
const ID_PREVPAGE: c_int = 100;
const ID_NEXTPAGE: c_int = 101;
const ID_BACK: c_int = 102;

#[repr(C)]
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

/*
=================
PlayerModel_UpdateGrid
=================
*/
unsafe fn PlayerModel_UpdateGrid(s_playermodel: *mut playermodel_t) {
    let s = &mut *addr_of_mut!((*s_playermodel));

    let mut j = s.modelpage.wrapping_mul(MAX_MODELSPERPAGE);
    for i in 0..(PLAYERGRID_ROWS * PLAYERGRID_COLS) as usize {
        if j < s.nummodels {
            // model/skin portrait
            s.pics[i].generic.name = s.modelnames.as_mut_ptr().offset(j as isize) as *mut c_char;
            s.picbuttons[i].generic.flags &= !QMF_INACTIVE;
        } else {
            // dead slot
            s.pics[i].generic.name = null_mut();
            s.picbuttons[i].generic.flags |= QMF_INACTIVE;
        }

        s.pics[i].generic.flags &= !QMF_HIGHLIGHT;
        s.pics[i].shader = 0;
        s.picbuttons[i].generic.flags |= QMF_PULSEIFFOCUS;
        j = j.wrapping_add(1);
    }

    if s.selectedmodel / MAX_MODELSPERPAGE == s.modelpage {
        // set selected model
        let i = (s.selectedmodel % MAX_MODELSPERPAGE) as isize;

        (*s.pics.as_mut_ptr().offset(i)).generic.flags |= QMF_HIGHLIGHT;
        (*s.picbuttons.as_mut_ptr().offset(i)).generic.flags &= !QMF_PULSEIFFOCUS;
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
unsafe fn PlayerModel_UpdateModel(ui: &mut Ui, s_playermodel: *mut playermodel_t) {
    let mut viewangles: vec3_t = [0.0; 3];
    let mut moveangles: vec3_t; // set below, as the C
    let s = &mut *addr_of_mut!((*s_playermodel));

    s.playerinfo = std::mem::zeroed();

    viewangles[YAW] = (180 - 30) as f32;
    viewangles[PITCH] = 0.0;
    viewangles[ROLL] = 0.0;
    moveangles = [0.0; 3]; // VectorClear

    UI_PlayerInfo_SetModel(&mut s.playerinfo, s.modelskin.as_ptr());
    UI_PlayerInfo_SetInfo(
        ui,
        &mut s.playerinfo,
        LEGS_IDLE as c_int,
        TORSO_STAND as c_int,
        viewangles.as_mut_ptr(),
        moveangles.as_mut_ptr(),
        WP_MACHINEGUN,
        qfalse,
    );
}

/*
=================
PlayerModel_SaveChanges
=================
*/
unsafe fn PlayerModel_SaveChanges(s_playermodel: *mut playermodel_t) {
    let skin = (*s_playermodel).modelskin.as_ptr();
    trap_Cvar_Set(c"model", cstr_ptr(skin));
    trap_Cvar_Set(c"headmodel", cstr_ptr(skin));
    trap_Cvar_Set(c"team_model", cstr_ptr(skin));
    trap_Cvar_Set(c"team_headmodel", cstr_ptr(skin));
}

/*
=================
PlayerModel_MenuEvent
=================
*/
unsafe fn PlayerModel_MenuEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_playermodel: *mut playermodel_t = ui.menu::<playermodel_t>();
    if event != QM_ACTIVATED {
        return;
    }

    let s = &mut *addr_of_mut!((*s_playermodel));
    match (*(ptr as *mut menucommon_s)).id {
        ID_PREVPAGE => {
            if s.modelpage > 0 {
                s.modelpage -= 1;
                PlayerModel_UpdateGrid(s_playermodel);
            }
        }

        ID_NEXTPAGE => {
            if s.modelpage < s.numpages - 1 {
                s.modelpage += 1;
                PlayerModel_UpdateGrid(s_playermodel);
            }
        }

        ID_BACK => {
            PlayerModel_SaveChanges(s_playermodel);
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
unsafe fn PlayerModel_MenuKey(ui: &mut Ui, key: c_int) -> sfxHandle_t {
    let s_playermodel: *mut playermodel_t = ui.menu::<playermodel_t>();
    let s = &mut *addr_of_mut!((*s_playermodel));

    match key as keyNum_t {
        K_KP_LEFTARROW | K_LEFTARROW => {
            let m = Menu_ItemAtCursor(&mut s.menu) as *mut menucommon_s;
            let picnum = (*m).id - ID_PLAYERPIC0;
            if (0..=15).contains(&picnum) {
                if picnum > 0 {
                    Menu_SetCursor(ui, &mut s.menu, s.menu.cursor - 1);
                    return ui.qm.menu_move_sound;
                } else if s.modelpage > 0 {
                    s.modelpage -= 1;
                    Menu_SetCursor(ui, &mut s.menu, s.menu.cursor + 15);
                    PlayerModel_UpdateGrid(s_playermodel);
                    return ui.qm.menu_move_sound;
                } else {
                    return ui.qm.menu_buzz_sound;
                }
            }
        }

        K_KP_RIGHTARROW | K_RIGHTARROW => {
            let m = Menu_ItemAtCursor(&mut s.menu) as *mut menucommon_s;
            let picnum = (*m).id - ID_PLAYERPIC0;
            if (0..=15).contains(&picnum) {
                if picnum < 15 && s.modelpage * MAX_MODELSPERPAGE + picnum + 1 < s.nummodels {
                    Menu_SetCursor(ui, &mut s.menu, s.menu.cursor + 1);
                    return ui.qm.menu_move_sound;
                } else if picnum == 15 && s.modelpage < s.numpages - 1 {
                    s.modelpage += 1;
                    Menu_SetCursor(ui, &mut s.menu, s.menu.cursor - 15);
                    PlayerModel_UpdateGrid(s_playermodel);
                    return ui.qm.menu_move_sound;
                } else {
                    return ui.qm.menu_buzz_sound;
                }
            }
        }

        K_MOUSE2 | K_ESCAPE => {
            PlayerModel_SaveChanges(s_playermodel);
        }
        _ => {}
    }

    Menu_DefaultKey(ui, &mut s.menu, key)
}

/// Splits `models/players/<model>/icon_<skin>` at pdest (the "icon_"):
/// the model and skin names into the menu's texts, upper case.
unsafe fn PlayerModel_SetNames(s: &mut playermodel_t, buffptr: *const c_char, pdest: *const c_char) {
    // seperate the model name
    let mut maxlen = pdest.offset_from(buffptr) as c_int;
    if maxlen > 16 {
        maxlen = 16;
    }
    Q_strncpyz(s.modelname.string, buffptr, maxlen);
    Q_strupr(s.modelname.string);

    // seperate the skin name
    maxlen = strlen(pdest.add(5)) as c_int + 1;
    if maxlen > 16 {
        maxlen = 16;
    }
    Q_strncpyz(s.skinname.string, pdest.add(5), maxlen);
    Q_strupr(s.skinname.string);
}

/*
=================
PlayerModel_PicEvent
=================
*/
unsafe fn PlayerModel_PicEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_playermodel: *mut playermodel_t = ui.menu::<playermodel_t>();
    if event != QM_ACTIVATED {
        return;
    }

    let s = &mut *addr_of_mut!((*s_playermodel));
    for i in 0..(PLAYERGRID_ROWS * PLAYERGRID_COLS) as usize {
        // reset
        s.pics[i].generic.flags &= !QMF_HIGHLIGHT;
        s.picbuttons[i].generic.flags |= QMF_PULSEIFFOCUS;
    }

    // set selected
    let i = (*(ptr as *mut menucommon_s)).id - ID_PLAYERPIC0;
    s.pics[i as usize].generic.flags |= QMF_HIGHLIGHT;
    s.picbuttons[i as usize].generic.flags &= !QMF_PULSEIFFOCUS;

    // get model and strip icon_
    let modelnum = s.modelpage * MAX_MODELSPERPAGE + i;
    let buffptr =
        (s.modelnames.as_mut_ptr().offset(modelnum as isize) as *mut c_char).add(strlen(c!("models/players/")));
    let pdest = strstr(buffptr, c!("icon_"));
    if !pdest.is_null() {
        // track the whole model/skin name
        Q_strncpyz(s.modelskin.as_mut_ptr(), buffptr, pdest.offset_from(buffptr) as c_int + 1);
        strcat(s.modelskin.as_mut_ptr(), pdest.add(5));

        PlayerModel_SetNames(s, buffptr, pdest);

        s.selectedmodel = modelnum;

        if trap_MemoryRemaining() > LOW_MEMORY {
            PlayerModel_UpdateModel(ui, s_playermodel);
        }
    }
}

/*
=================
PlayerModel_DrawPlayer
=================
*/
unsafe fn PlayerModel_DrawPlayer(ui: &mut Ui, self_: *mut c_void) {
    let s_playermodel: *mut playermodel_t = ui.menu::<playermodel_t>();
    let b = &mut *(self_ as *mut menubitmap_s);

    if trap_MemoryRemaining() <= LOW_MEMORY {
        UI_DrawProportionalString(
            ui,
            b.generic.x,
            b.generic.y + b.height / 2,
            c!("LOW MEMORY"),
            UI_LEFT,
            color_red.as_ptr().cast_mut(),
        );
        return;
    }

    UI_DrawPlayer(
        ui,
        b.generic.x as f32,
        b.generic.y as f32,
        b.width as f32,
        b.height as f32,
        addr_of_mut!((*s_playermodel).playerinfo),
        ui.uis.realtime / 2,
    );
}

/*
=================
PlayerModel_BuildList
=================
*/
unsafe fn PlayerModel_BuildList(s_playermodel: *mut playermodel_t) {
    let mut dirlist = [0 as c_char; 2048];
    let mut filelist = [0 as c_char; 2048];
    let mut skinname = [0 as c_char; 64];
    let s = &mut *addr_of_mut!((*s_playermodel));

    let precache: qboolean = c_ftoi(trap_Cvar_VariableValue(c"com_buildscript")) as qboolean;

    s.modelpage = 0;
    s.nummodels = 0;

    // iterate directory of all player models
    let numdirs = trap_FS_GetFileList(c"models/players", c"/", &mut dirlist[..2048]);
    let mut dirptr = dirlist.as_mut_ptr();
    let mut i = 0;
    while i < numdirs && s.nummodels < MAX_PLAYERMODELS {
        let dirlen = strlen(dirptr);

        if dirlen != 0 && *dirptr.add(dirlen - 1) == b'/' as c_char {
            *dirptr.add(dirlen - 1) = 0;
        }

        if strcmp(dirptr, c!(".")) != 0 && strcmp(dirptr, c!("..")) != 0 {
            // iterate all skin files in directory
            let numfiles =
                trap_FS_GetFileList(cstr_ptr(va!(c!("models/players/%s"), dirptr)), c"tga", &mut filelist[..2048]);
            let mut fileptr = filelist.as_mut_ptr();
            let mut j = 0;
            while j < numfiles && s.nummodels < MAX_PLAYERMODELS {
                let filelen = strlen(fileptr);

                COM_StripExtension(fileptr, skinname.as_mut_ptr());

                // look for icon_????
                if Q_stricmpn(skinname.as_ptr(), c!("icon_"), 5) == 0 {
                    let n = s.nummodels as usize;
                    s.nummodels += 1;
                    com_sprintf!(
                        s.modelnames[n].as_mut_ptr(),
                        128,
                        c!("models/players/%s/%s"),
                        dirptr,
                        skinname.as_ptr(),
                    );
                    //if (s_playermodel.nummodels >= MAX_PLAYERMODELS)
                    //	return;
                }

                if precache != 0 {
                    trap_S_RegisterSound(
                        cstr_ptr(va!(c!("sound/player/announce/%s_wins.wav"), skinname.as_ptr())),
                        false,
                    );
                }

                j += 1;
                fileptr = fileptr.add(filelen + 1);
            }
        }

        i += 1;
        dirptr = dirptr.add(dirlen + 1);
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
unsafe fn PlayerModel_SetMenuItems(s_playermodel: *mut playermodel_t) {
    let mut modelskin = [0 as c_char; 64];
    let s = &mut *addr_of_mut!((*s_playermodel));

    // name
    trap_Cvar_VariableStringBuffer(c"name", cbuf(s.playername.string, 16));
    Q_CleanStr(s.playername.string);

    // model
    trap_Cvar_VariableStringBuffer(c"model", &mut s.modelskin[..64]);

    // find model in our list
    for i in 0..s.nummodels {
        // strip icon_
        let buffptr = s.modelnames[i as usize].as_mut_ptr().add(strlen(c!("models/players/")));
        let pdest = strstr(buffptr, c!("icon_"));
        if !pdest.is_null() {
            Q_strncpyz(modelskin.as_mut_ptr(), buffptr, pdest.offset_from(buffptr) as c_int + 1);
            strcat(modelskin.as_mut_ptr(), pdest.add(5));
        } else {
            continue;
        }

        if Q_stricmp(s.modelskin.as_ptr(), modelskin.as_ptr()) == 0 {
            // found pic, set selection here
            s.selectedmodel = i;
            s.modelpage = i / MAX_MODELSPERPAGE;

            PlayerModel_SetNames(s, buffptr, pdest);
            break;
        }
    }
}

/*
=================
PlayerModel_MenuInit
=================
*/
unsafe fn PlayerModel_MenuInit(ui: &mut Ui) -> Box<playermodel_t> {
    // zero set all our globals
    let mut s_playermodel_box: Box<playermodel_t> = Box::<playermodel_t>::new_zeroed().assume_init();
    let s_playermodel: *mut playermodel_t = &mut *s_playermodel_box;
    let s = &mut *addr_of_mut!((*s_playermodel));

    PlayerModel_Cache(s_playermodel);

    s.menu.key = Some(PlayerModel_MenuKey);
    s.menu.wrapAround = qtrue;
    s.menu.fullscreen = qtrue;

    s.banner.generic.type_ = MTYPE_BTEXT;
    s.banner.generic.x = 320;
    s.banner.generic.y = 16;
    s.banner.string = c!("PLAYER MODEL") as *mut c_char;
    s.banner.color = color_white.as_ptr().cast_mut();
    s.banner.style = UI_CENTER;

    s.framel.generic.type_ = MTYPE_BITMAP;
    s.framel.generic.name = MODEL_FRAMEL as *mut c_char;
    s.framel.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    s.framel.generic.x = 0;
    s.framel.generic.y = 78;
    s.framel.width = 256;
    s.framel.height = 329;

    s.framer.generic.type_ = MTYPE_BITMAP;
    s.framer.generic.name = MODEL_FRAMER as *mut c_char;
    s.framer.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    s.framer.generic.x = 376;
    s.framer.generic.y = 76;
    s.framer.width = 256;
    s.framer.height = 334;

    s.ports.generic.type_ = MTYPE_BITMAP;
    s.ports.generic.name = MODEL_PORTS as *mut c_char;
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
            p.focuspic = MODEL_SELECTED as *mut c_char;
            p.focuscolor = colorRed.as_ptr().cast_mut();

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
            b.focuspic = MODEL_SELECT as *mut c_char;
            b.focuscolor = colorRed.as_ptr().cast_mut();

            x += 64 + 6;
            k += 1;
        }
        y += 64 + 6;
    }

    s.playername.generic.type_ = MTYPE_PTEXT;
    s.playername.generic.flags = QMF_CENTER_JUSTIFY | QMF_INACTIVE;
    s.playername.generic.x = 320;
    s.playername.generic.y = 440;
    s.playername.string = s.names[0].as_mut_ptr();
    s.playername.style = UI_CENTER;
    s.playername.color = text_color_normal.as_ptr().cast_mut();

    s.modelname.generic.type_ = MTYPE_PTEXT;
    s.modelname.generic.flags = QMF_CENTER_JUSTIFY | QMF_INACTIVE;
    s.modelname.generic.x = 497;
    s.modelname.generic.y = 54;
    s.modelname.string = s.names[1].as_mut_ptr();
    s.modelname.style = UI_CENTER;
    s.modelname.color = text_color_normal.as_ptr().cast_mut();

    s.skinname.generic.type_ = MTYPE_PTEXT;
    s.skinname.generic.flags = QMF_CENTER_JUSTIFY | QMF_INACTIVE;
    s.skinname.generic.x = 497;
    s.skinname.generic.y = 394;
    s.skinname.string = s.names[2].as_mut_ptr();
    s.skinname.style = UI_CENTER;
    s.skinname.color = text_color_normal.as_ptr().cast_mut();

    s.player.generic.type_ = MTYPE_BITMAP;
    s.player.generic.flags = QMF_INACTIVE;
    s.player.generic.ownerdraw = Some(PlayerModel_DrawPlayer);
    s.player.generic.x = 400;
    s.player.generic.y = -40;
    s.player.width = 32 * 10;
    s.player.height = 56 * 10;

    s.arrows.generic.type_ = MTYPE_BITMAP;
    s.arrows.generic.name = MODEL_ARROWS as *mut c_char;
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
    s.left.focuspic = MODEL_ARROWSL as *mut c_char;

    s.right.generic.type_ = MTYPE_BITMAP;
    s.right.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.right.generic.callback = Some(PlayerModel_MenuEvent);
    s.right.generic.id = ID_NEXTPAGE;
    s.right.generic.x = 125 + 61;
    s.right.generic.y = 340;
    s.right.width = 64;
    s.right.height = 32;
    s.right.focuspic = MODEL_ARROWSR as *mut c_char;

    s.back.generic.type_ = MTYPE_BITMAP;
    s.back.generic.name = MODEL_BACK0 as *mut c_char;
    s.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.back.generic.callback = Some(PlayerModel_MenuEvent);
    s.back.generic.id = ID_BACK;
    s.back.generic.x = 0;
    s.back.generic.y = 480 - 64;
    s.back.width = 128;
    s.back.height = 64;
    s.back.focuspic = MODEL_BACK1 as *mut c_char;

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.banner) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.framel) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.framer) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.ports) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.playername) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.modelname) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.skinname) as *mut c_void);

    for i in 0..MAX_MODELSPERPAGE as usize {
        Menu_AddItem(&mut s.menu, addr_of_mut!(s.pics[i]) as *mut c_void);
        Menu_AddItem(&mut s.menu, addr_of_mut!(s.picbuttons[i]) as *mut c_void);
    }

    Menu_AddItem(&mut s.menu, addr_of_mut!(s.player) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.arrows) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.left) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.right) as *mut c_void);
    Menu_AddItem(&mut s.menu, addr_of_mut!(s.back) as *mut c_void);

    // find all available models
    //	PlayerModel_BuildList();

    // set initial states
    PlayerModel_SetMenuItems(s_playermodel);

    // update user interface
    PlayerModel_UpdateGrid(s_playermodel);
    PlayerModel_UpdateModel(ui, s_playermodel);

    s_playermodel_box
}

/*
=================
PlayerModel_Cache
=================
*/
pub unsafe fn PlayerModel_Cache(s_playermodel: *mut playermodel_t) {
    let mut i = 0;
    while !playermodel_artlist[i].is_null() {
        trap_R_RegisterShaderNoMip(cstr_ptr(playermodel_artlist[i]));
        i += 1;
    }

    PlayerModel_BuildList(s_playermodel);
    for i in 0..(*s_playermodel).nummodels as usize {
        trap_R_RegisterShaderNoMip(cstr(&(*s_playermodel).modelnames[i]));
    }
}

pub unsafe fn UI_PlayerModelMenu(ui: &mut Ui) {
    let mut s_playermodel_box = PlayerModel_MenuInit(ui);
    let s_playermodel: *mut playermodel_t = &raw mut *s_playermodel_box;

    UI_PushMenu(ui, Menu::from(s_playermodel_box));

    let sel = (*s_playermodel).selectedmodel % MAX_MODELSPERPAGE;
    Menu_SetCursorToItem(
        ui,
        addr_of_mut!((*s_playermodel).menu),
        (*s_playermodel).pics.as_mut_ptr().offset(sel as isize) as *mut c_void,
    );
}
