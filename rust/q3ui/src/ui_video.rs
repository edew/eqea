//! ui_video.c: the driver info and graphics options menus.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*
=======================================================================

DRIVER INFORMATION MENU

=======================================================================
*/

const DRIVERINFO_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const DRIVERINFO_FRAMER: *const c_char = c!("menu/art/frame1_r");
const DRIVERINFO_BACK0: *const c_char = c!("menu/art/back_0");
const DRIVERINFO_BACK1: *const c_char = c!("menu/art/back_1");

#[used]
static driverinfo_artlist: Table<[*mut c_char; 5]> = Table([
    DRIVERINFO_FRAMEL as *mut c_char,
    DRIVERINFO_FRAMER as *mut c_char,
    DRIVERINFO_BACK0 as *mut c_char,
    DRIVERINFO_BACK1 as *mut c_char,
    null_mut(),
]);

const ID_DRIVERINFOBACK: c_int = 100;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct driverinfo_t {
    pub menu: menuframework_s,
    banner: menutext_s,
    back: menubitmap_s,
    framel: menubitmap_s,
    framer: menubitmap_s,
    stringbuff: [c_char; 1024],
    strings: [*mut c_char; 64],
    numstrings: c_int,
}

/*
=================
DriverInfo_Event
=================
*/
unsafe fn DriverInfo_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    if event != QM_ACTIVATED {
        return;
    }

    if (*(ptr as *mut menucommon_s)).id == ID_DRIVERINFOBACK {
        UI_PopMenu(ui);
    }
}

/*
=================
DriverInfo_MenuDraw
=================
*/
unsafe fn DriverInfo_MenuDraw(ui: &mut Ui) {
    let s_driverinfo: *mut driverinfo_t = ui.menu::<driverinfo_t>();
    let d = &mut *addr_of_mut!((*s_driverinfo));
    let g = &*addr_of!(ui.uis.glconfig);
    let normal = text_color_normal.as_ptr().cast_mut();

    Menu_Draw(ui, &mut d.menu);

    UI_DrawString(ui, 320, 80, c!("VENDOR"), UI_CENTER | UI_SMALLFONT, color_red.as_ptr().cast_mut());
    UI_DrawString(ui, 320, 152, c!("PIXELFORMAT"), UI_CENTER | UI_SMALLFONT, color_red.as_ptr().cast_mut());
    UI_DrawString(ui, 320, 192, c!("EXTENSIONS"), UI_CENTER | UI_SMALLFONT, color_red.as_ptr().cast_mut());

    UI_DrawString(ui, 320, 80 + 16, g.vendor_string.as_ptr(), UI_CENTER | UI_SMALLFONT, normal);
    UI_DrawString(ui, 320, 96 + 16, g.version_string.as_ptr(), UI_CENTER | UI_SMALLFONT, normal);
    UI_DrawString(ui, 320, 112 + 16, g.renderer_string.as_ptr(), UI_CENTER | UI_SMALLFONT, normal);
    UI_DrawString(
        ui,
        320,
        152 + 16,
        va!(c!("color(%d-bits) Z(%d-bits) stencil(%d-bits)"), g.colorBits, g.depthBits, g.stencilBits,),
        UI_CENTER | UI_SMALLFONT,
        normal,
    );

    // double column
    let mut y = 192 + 16;
    for i in 0..(d.numstrings / 2) as usize {
        UI_DrawString(ui, 320 - 4, y, d.strings[i * 2], UI_RIGHT | UI_SMALLFONT, normal);
        UI_DrawString(ui, 320 + 4, y, d.strings[i * 2 + 1], UI_LEFT | UI_SMALLFONT, normal);
        y += SMALLCHAR_HEIGHT;
    }

    if d.numstrings & 1 != 0 {
        UI_DrawString(ui, 320, y, d.strings[(d.numstrings - 1) as usize], UI_CENTER | UI_SMALLFONT, normal);
    }
}

/*
=================
DriverInfo_Cache
=================
*/
pub unsafe fn DriverInfo_Cache() {
    // touch all our pics
    let mut i = 0;
    loop {
        if driverinfo_artlist[i].is_null() {
            break;
        }
        trap_R_RegisterShaderNoMip(cstr_ptr(driverinfo_artlist[i]));
        i += 1;
    }
}

/*
=================
UI_DriverInfo_Menu
=================
*/
unsafe fn UI_DriverInfo_Menu(ui: &mut Ui) {
    // zero set all our globals
    let mut s_driverinfo_box: Box<driverinfo_t> = Box::<driverinfo_t>::new_zeroed().assume_init();
    let s_driverinfo: *mut driverinfo_t = &mut *s_driverinfo_box;
    let d = &mut *addr_of_mut!((*s_driverinfo));

    DriverInfo_Cache();

    d.menu.fullscreen = qtrue;
    d.menu.draw = Some(DriverInfo_MenuDraw);

    d.banner.generic.type_ = MTYPE_BTEXT;
    d.banner.generic.x = 320;
    d.banner.generic.y = 16;
    d.banner.string = c!("DRIVER INFO") as *mut c_char;
    d.banner.color = color_white.as_ptr().cast_mut();
    d.banner.style = UI_CENTER;

    d.framel.generic.type_ = MTYPE_BITMAP;
    d.framel.generic.name = DRIVERINFO_FRAMEL as *mut c_char;
    d.framel.generic.flags = QMF_INACTIVE;
    d.framel.generic.x = 0;
    d.framel.generic.y = 78;
    d.framel.width = 256;
    d.framel.height = 329;

    d.framer.generic.type_ = MTYPE_BITMAP;
    d.framer.generic.name = DRIVERINFO_FRAMER as *mut c_char;
    d.framer.generic.flags = QMF_INACTIVE;
    d.framer.generic.x = 376;
    d.framer.generic.y = 76;
    d.framer.width = 256;
    d.framer.height = 334;

    d.back.generic.type_ = MTYPE_BITMAP;
    d.back.generic.name = DRIVERINFO_BACK0 as *mut c_char;
    d.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    d.back.generic.callback = Some(DriverInfo_Event);
    d.back.generic.id = ID_DRIVERINFOBACK;
    d.back.generic.x = 0;
    d.back.generic.y = 480 - 64;
    d.back.width = 128;
    d.back.height = 64;
    d.back.focuspic = DRIVERINFO_BACK1 as *mut c_char;

    // TTimo: overflow with particularly long GL extensions (such as the gf3)
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=399
    // NOTE: could have pushed the size of stringbuff, but the list is already out of the screen
    // (no matter what your resolution)
    Q_strncpyz(d.stringbuff.as_mut_ptr(), ui.uis.glconfig.extensions_string.as_ptr(), 1024);

    // build null terminated extension strings
    let mut eptr = d.stringbuff.as_mut_ptr();
    while d.numstrings < 40 && *eptr != 0 {
        while *eptr != 0 && *eptr == b' ' as c_char {
            *eptr = 0;
            eptr = eptr.add(1);
        }

        // track start of valid string
        if *eptr != 0 && *eptr != b' ' as c_char {
            d.strings[d.numstrings as usize] = eptr;
            d.numstrings += 1;
        }

        while *eptr != 0 && *eptr != b' ' as c_char {
            eptr = eptr.add(1);
        }
    }

    // safety length strings for display
    for i in 0..d.numstrings as usize {
        let len = strlen(d.strings[i]);
        if len > 32 {
            *d.strings[i].add(len - 1) = b'>' as c_char;
            *d.strings[i].add(len) = 0;
        }
    }

    Menu_AddItem(&mut d.menu, addr_of_mut!(d.banner) as *mut c_void);
    Menu_AddItem(&mut d.menu, addr_of_mut!(d.framel) as *mut c_void);
    Menu_AddItem(&mut d.menu, addr_of_mut!(d.framer) as *mut c_void);
    Menu_AddItem(&mut d.menu, addr_of_mut!(d.back) as *mut c_void);

    UI_PushMenu(ui, Menu::from(s_driverinfo_box));
}

/*
=======================================================================

GRAPHICS OPTIONS MENU

=======================================================================
*/

const GRAPHICSOPTIONS_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const GRAPHICSOPTIONS_FRAMER: *const c_char = c!("menu/art/frame1_r");
const GRAPHICSOPTIONS_BACK0: *const c_char = c!("menu/art/back_0");
const GRAPHICSOPTIONS_BACK1: *const c_char = c!("menu/art/back_1");
const GRAPHICSOPTIONS_ACCEPT0: *const c_char = c!("menu/art/accept_0");
const GRAPHICSOPTIONS_ACCEPT1: *const c_char = c!("menu/art/accept_1");

#[used]
static s_drivers: Table<[*const c_char; 3]> =
    Table([OPENGL_DRIVER_NAME.as_ptr() as *const c_char, _3DFX_DRIVER_NAME.as_ptr() as *const c_char, null()]);

const ID_BACK2: c_int = 101;
const ID_LIST: c_int = 103;
const ID_MODE: c_int = 104;
const ID_DRIVERINFO: c_int = 105;
const ID_GRAPHICS: c_int = 106;
const ID_DISPLAY: c_int = 107;
const ID_SOUND: c_int = 108;
const ID_NETWORK: c_int = 109;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct graphicsoptions_t {
    pub menu: menuframework_s,

    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,

    graphics: menutext_s,
    display: menutext_s,
    sound: menutext_s,
    network: menutext_s,

    list: menulist_s,
    mode: menulist_s,
    driver: menulist_s,
    tq: menuslider_s,
    fs: menulist_s,
    lighting: menulist_s,
    allow_extensions: menulist_s,
    texturebits: menulist_s,
    colordepth: menulist_s,
    geometry: menulist_s,
    filter: menulist_s,
    driverinfo: menutext_s,

    apply: menubitmap_s,
    back: menubitmap_s,

    /// s_ivo: the video options as the menu found them
    ivo: InitialVideoOptions_s,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct InitialVideoOptions_s {
    mode: c_int,
    fullscreen: qboolean,
    tq: c_int,
    lighting: c_int,
    colordepth: c_int,
    texturebits: c_int,
    geometry: c_int,
    filter: c_int,
    driver: c_int,
    extensions: qboolean,
}

const fn ivo(
    mode: c_int,
    fullscreen: qboolean,
    tq: c_int,
    lighting: c_int,
    colordepth: c_int,
    texturebits: c_int,
    geometry: c_int,
    filter: c_int,
    driver: c_int,
    extensions: qboolean,
) -> InitialVideoOptions_s {
    InitialVideoOptions_s {
        mode,
        fullscreen,
        tq,
        lighting,
        colordepth,
        texturebits,
        geometry,
        filter,
        driver,
        extensions,
    }
}

#[used]
static s_ivo_templates: Table<[InitialVideoOptions_s; 5]> = Table([
    ivo(4, qtrue, 2, 0, 2, 2, 1, 1, 0, qtrue), // JDC: this was tq 3
    ivo(3, qtrue, 2, 0, 0, 0, 1, 0, 0, qtrue),
    ivo(2, qtrue, 1, 0, 1, 0, 0, 0, 0, qtrue),
    ivo(2, qtrue, 1, 1, 1, 0, 0, 0, 0, qtrue),
    ivo(3, qtrue, 1, 0, 0, 0, 1, 0, 0, qtrue),
]);

const NUM_IVO_TEMPLATES: c_int = 5;

/*
=================
GraphicsOptions_GetInitialVideo
=================
*/
unsafe fn GraphicsOptions_GetInitialVideo(s_graphicsoptions: *mut graphicsoptions_t) {
    let g = &*addr_of!((*s_graphicsoptions));
    let i = &mut *addr_of_mut!((*s_graphicsoptions).ivo);
    i.colordepth = g.colordepth.curvalue;
    i.driver = g.driver.curvalue;
    i.mode = g.mode.curvalue;
    i.fullscreen = g.fs.curvalue as qboolean;
    i.extensions = g.allow_extensions.curvalue as qboolean;
    i.tq = c_ftoi(g.tq.curvalue);
    i.lighting = g.lighting.curvalue;
    i.geometry = g.geometry.curvalue;
    i.filter = g.filter.curvalue;
    i.texturebits = g.texturebits.curvalue;
}

/*
=================
GraphicsOptions_CheckConfig
=================
*/
unsafe fn GraphicsOptions_CheckConfig(s_graphicsoptions: *mut graphicsoptions_t) {
    let g = &mut *addr_of_mut!((*s_graphicsoptions));

    for i in 0..NUM_IVO_TEMPLATES {
        let t = &s_ivo_templates[i as usize];
        if t.colordepth != g.colordepth.curvalue {
            continue;
        }
        if t.driver != g.driver.curvalue {
            continue;
        }
        if t.mode != g.mode.curvalue {
            continue;
        }
        if t.fullscreen != g.fs.curvalue as qboolean {
            continue;
        }
        if t.tq as f32 != g.tq.curvalue {
            continue;
        }
        if t.lighting != g.lighting.curvalue {
            continue;
        }
        if t.geometry != g.geometry.curvalue {
            continue;
        }
        if t.filter != g.filter.curvalue {
            continue;
        }
        //		if ( s_ivo_templates[i].texturebits != s_graphicsoptions.texturebits.curvalue )
        //			continue;
        g.list.curvalue = i;
        return;
    }
    g.list.curvalue = 4;
}

/*
=================
GraphicsOptions_UpdateMenuItems
=================
*/
unsafe fn GraphicsOptions_UpdateMenuItems(s_graphicsoptions: *mut graphicsoptions_t) {
    let g = &mut *addr_of_mut!((*s_graphicsoptions));
    let ivo = &*addr_of!((*s_graphicsoptions).ivo);

    if g.driver.curvalue == 1 {
        g.fs.curvalue = 1;
        g.fs.generic.flags |= QMF_GRAYED;
        g.colordepth.curvalue = 1;
    } else {
        g.fs.generic.flags &= !QMF_GRAYED;
    }

    if g.fs.curvalue == 0 || g.driver.curvalue == 1 {
        g.colordepth.curvalue = 0;
        g.colordepth.generic.flags |= QMF_GRAYED;
    } else {
        g.colordepth.generic.flags &= !QMF_GRAYED;
    }

    if g.allow_extensions.curvalue == 0 && g.texturebits.curvalue == 0 {
        g.texturebits.curvalue = 1;
    }

    g.apply.generic.flags |= QMF_HIDDEN | QMF_INACTIVE;

    let changed = ivo.mode != g.mode.curvalue
        || ivo.fullscreen != g.fs.curvalue as qboolean
        || ivo.extensions != g.allow_extensions.curvalue as qboolean
        || ivo.tq as f32 != g.tq.curvalue
        || ivo.lighting != g.lighting.curvalue
        || ivo.colordepth != g.colordepth.curvalue
        || ivo.driver != g.driver.curvalue
        || ivo.texturebits != g.texturebits.curvalue
        || ivo.geometry != g.geometry.curvalue
        || ivo.filter != g.filter.curvalue;
    if changed {
        g.apply.generic.flags &= !(QMF_HIDDEN | QMF_INACTIVE);
    }

    GraphicsOptions_CheckConfig(s_graphicsoptions);
}

/*
=================
GraphicsOptions_ApplyChanges
=================
*/
unsafe fn GraphicsOptions_ApplyChanges(ui: &mut Ui, _unused: *mut c_void, notification: c_int) {
    let s_graphicsoptions: *mut graphicsoptions_t = ui.menu::<graphicsoptions_t>();
    if notification != QM_ACTIVATED {
        return;
    }

    let g = &*addr_of!((*s_graphicsoptions));

    match g.texturebits.curvalue {
        0 => trap_Cvar_SetValue(c"r_texturebits", 0.0),
        1 => trap_Cvar_SetValue(c"r_texturebits", 16.0),
        2 => trap_Cvar_SetValue(c"r_texturebits", 32.0),
        _ => {}
    }
    trap_Cvar_SetValue(c"r_picmip", 3.0 - g.tq.curvalue);
    trap_Cvar_SetValue(c"r_allowExtensions", g.allow_extensions.curvalue as f32);
    trap_Cvar_SetValue(c"r_mode", g.mode.curvalue as f32);
    trap_Cvar_SetValue(c"r_fullscreen", g.fs.curvalue as f32);
    trap_Cvar_Set(c"r_glDriver", cstr_ptr(*s_drivers.as_ptr().offset(g.driver.curvalue as isize)));
    match g.colordepth.curvalue {
        0 => {
            trap_Cvar_SetValue(c"r_colorbits", 0.0);
            trap_Cvar_SetValue(c"r_depthbits", 0.0);
            trap_Cvar_SetValue(c"r_stencilbits", 0.0);
        }
        1 => {
            trap_Cvar_SetValue(c"r_colorbits", 16.0);
            trap_Cvar_SetValue(c"r_depthbits", 16.0);
            trap_Cvar_SetValue(c"r_stencilbits", 0.0);
        }
        2 => {
            trap_Cvar_SetValue(c"r_colorbits", 32.0);
            trap_Cvar_SetValue(c"r_depthbits", 24.0);
        }
        _ => {}
    }
    trap_Cvar_SetValue(c"r_vertexLight", g.lighting.curvalue as f32);

    if g.geometry.curvalue == 2 {
        trap_Cvar_SetValue(c"r_lodBias", 0.0);
        trap_Cvar_SetValue(c"r_subdivisions", 4.0);
    } else if g.geometry.curvalue == 1 {
        trap_Cvar_SetValue(c"r_lodBias", 1.0);
        trap_Cvar_SetValue(c"r_subdivisions", 12.0);
    } else {
        trap_Cvar_SetValue(c"r_lodBias", 1.0);
        trap_Cvar_SetValue(c"r_subdivisions", 20.0);
    }

    if g.filter.curvalue != 0 {
        trap_Cvar_Set(c"r_textureMode", c"GL_LINEAR_MIPMAP_LINEAR");
    } else {
        trap_Cvar_Set(c"r_textureMode", c"GL_LINEAR_MIPMAP_NEAREST");
    }

    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"vid_restart\n");
}

/*
=================
GraphicsOptions_Event
=================
*/
unsafe fn GraphicsOptions_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_graphicsoptions: *mut graphicsoptions_t = ui.menu::<graphicsoptions_t>();
    if event != QM_ACTIVATED {
        return;
    }

    let g = &mut *addr_of_mut!((*s_graphicsoptions));
    match (*(ptr as *mut menucommon_s)).id {
        ID_MODE => {
            // clamp 3dfx video modes
            if g.driver.curvalue == 1 {
                if g.mode.curvalue < 2 {
                    g.mode.curvalue = 2;
                } else if g.mode.curvalue > 6 {
                    g.mode.curvalue = 6;
                }
            }
        }

        ID_LIST => {
            let ivo = &*s_ivo_templates.as_ptr().offset(g.list.curvalue as isize);

            g.mode.curvalue = ivo.mode;
            g.tq.curvalue = ivo.tq as f32;
            g.lighting.curvalue = ivo.lighting;
            g.colordepth.curvalue = ivo.colordepth;
            g.texturebits.curvalue = ivo.texturebits;
            g.geometry.curvalue = ivo.geometry;
            g.filter.curvalue = ivo.filter;
            g.fs.curvalue = ivo.fullscreen as c_int;
        }

        ID_DRIVERINFO => UI_DriverInfo_Menu(ui),

        ID_BACK2 => UI_PopMenu(ui),

        ID_GRAPHICS => {}

        ID_DISPLAY => {
            UI_PopMenu(ui);
            UI_DisplayOptionsMenu(ui);
        }

        ID_SOUND => {
            UI_PopMenu(ui);
            UI_SoundOptionsMenu(ui);
        }

        ID_NETWORK => {
            UI_PopMenu(ui);
            UI_NetworkOptionsMenu(ui);
        }
        _ => {}
    }
}

/*
================
GraphicsOptions_TQEvent
================
*/
unsafe fn GraphicsOptions_TQEvent(ui: &mut Ui, _ptr: *mut c_void, event: c_int) {
    let s_graphicsoptions: *mut graphicsoptions_t = ui.menu::<graphicsoptions_t>();
    if event != QM_ACTIVATED {
        return;
    }
    (*s_graphicsoptions).tq.curvalue = c_dtoi((*s_graphicsoptions).tq.curvalue as f64 + 0.5) as f32;
}

/*
================
GraphicsOptions_MenuDraw
================
*/
pub unsafe fn GraphicsOptions_MenuDraw(ui: &mut Ui) {
    let s_graphicsoptions: *mut graphicsoptions_t = ui.menu::<graphicsoptions_t>();
    //APSFIX - rework this
    GraphicsOptions_UpdateMenuItems(s_graphicsoptions);

    Menu_Draw(ui, addr_of_mut!((*s_graphicsoptions).menu));
}

/*
=================
GraphicsOptions_SetMenuItems
=================
*/
unsafe fn GraphicsOptions_SetMenuItems(s_graphicsoptions: *mut graphicsoptions_t) {
    let g = &mut *addr_of_mut!((*s_graphicsoptions));

    g.mode.curvalue = c_ftoi(trap_Cvar_VariableValue(c"r_mode"));
    if g.mode.curvalue < 0 {
        g.mode.curvalue = 3;
    }
    g.fs.curvalue = c_ftoi(trap_Cvar_VariableValue(c"r_fullscreen"));
    g.allow_extensions.curvalue = c_ftoi(trap_Cvar_VariableValue(c"r_allowExtensions"));
    g.tq.curvalue = 3.0 - trap_Cvar_VariableValue(c"r_picmip");
    if g.tq.curvalue < 0.0 {
        g.tq.curvalue = 0.0;
    } else if g.tq.curvalue > 3.0 {
        g.tq.curvalue = 3.0;
    }

    g.lighting.curvalue = (trap_Cvar_VariableValue(c"r_vertexLight") != 0.0) as c_int;
    g.texturebits.curvalue = match c_ftoi(trap_Cvar_VariableValue(c"r_texturebits")) {
        16 => 1,
        32 => 2,
        _ => 0,
    };

    if Q_stricmp(UI_Cvar_VariableString(c!("r_textureMode")), c!("GL_LINEAR_MIPMAP_NEAREST")) == 0 {
        g.filter.curvalue = 0;
    } else {
        g.filter.curvalue = 1;
    }

    if trap_Cvar_VariableValue(c"r_lodBias") > 0.0 {
        if trap_Cvar_VariableValue(c"r_subdivisions") >= 20.0 {
            g.geometry.curvalue = 0;
        } else {
            g.geometry.curvalue = 1;
        }
    } else {
        g.geometry.curvalue = 2;
    }

    g.colordepth.curvalue = match c_ftoi(trap_Cvar_VariableValue(c"r_colorbits")) {
        16 => 1,
        32 => 2,
        _ => 0,
    };

    if g.fs.curvalue == 0 {
        g.colordepth.curvalue = 0;
    }
    if g.driver.curvalue == 1 {
        g.colordepth.curvalue = 1;
    }
}

/// A spin control of the menu's right column.
fn GraphicsOptions_Spin(l: &mut menulist_s, name: *const c_char, y: c_int, itemnames: *mut *const c_char) {
    l.generic.type_ = MTYPE_SPINCONTROL;
    l.generic.name = name as *mut c_char;
    l.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    l.generic.x = 400;
    l.generic.y = y;
    l.itemnames = itemnames;
}

/// One of the GRAPHICS / DISPLAY / SOUND / NETWORK tabs.
fn GraphicsOptions_Tab(t: &mut menutext_s, flags: c_uint, id: c_int, y: c_int, string: *const c_char) {
    t.generic.type_ = MTYPE_PTEXT;
    t.generic.flags = flags;
    t.generic.id = id;
    t.generic.callback = Some(GraphicsOptions_Event);
    t.generic.x = 216;
    t.generic.y = y;
    t.string = string as *mut c_char;
    t.style = UI_RIGHT;
    t.color = color_red.as_ptr().cast_mut();
}

/*
================
GraphicsOptions_MenuInit
================
*/
pub unsafe fn GraphicsOptions_MenuInit(ui: &mut Ui) -> Box<graphicsoptions_t> {
    #[used]
    static s_driver_names: Table<[*const c_char; 3]> = Table([c!("Default"), c!("Voodoo"), null()]);

    #[used]
    static tq_names: Table<[*const c_char; 4]> = Table([c!("Default"), c!("16 bit"), c!("32 bit"), null()]);

    #[used]
    static s_graphics_options_names: Table<[*const c_char; 6]> =
        Table([c!("High Quality"), c!("Normal"), c!("Fast"), c!("Fastest"), c!("Custom"), null()]);

    #[used]
    static lighting_names: Table<[*const c_char; 3]> = Table([c!("Lightmap"), c!("Vertex"), null()]);

    #[used]
    static colordepth_names: Table<[*const c_char; 4]> = Table([c!("Default"), c!("16 bit"), c!("32 bit"), null()]);

    #[used]
    static resolutions: Table<[*const c_char; 13]> = Table([
        c!("320x240"),
        c!("400x300"),
        c!("512x384"),
        c!("640x480"),
        c!("800x600"),
        c!("960x720"),
        c!("1024x768"),
        c!("1152x864"),
        c!("1280x1024"),
        c!("1600x1200"),
        c!("2048x1536"),
        c!("856x480 wide screen"),
        null(),
    ]);

    #[used]
    static filter_names: Table<[*const c_char; 3]> = Table([c!("Bilinear"), c!("Trilinear"), null()]);

    #[used]
    static quality_names: Table<[*const c_char; 4]> = Table([c!("Low"), c!("Medium"), c!("High"), null()]);

    #[used]
    static enabled_names: Table<[*const c_char; 3]> = Table([c!("Off"), c!("On"), null()]);

    // zero set all our globals
    let mut s_graphicsoptions_box: Box<graphicsoptions_t> = Box::<graphicsoptions_t>::new_zeroed().assume_init();
    let s_graphicsoptions: *mut graphicsoptions_t = &mut *s_graphicsoptions_box;
    let g = &mut *addr_of_mut!((*s_graphicsoptions));

    GraphicsOptions_Cache();

    g.menu.wrapAround = qtrue;
    g.menu.fullscreen = qtrue;
    g.menu.draw = Some(GraphicsOptions_MenuDraw);

    g.banner.generic.type_ = MTYPE_BTEXT;
    g.banner.generic.x = 320;
    g.banner.generic.y = 16;
    g.banner.string = c!("SYSTEM SETUP") as *mut c_char;
    g.banner.color = color_white.as_ptr().cast_mut();
    g.banner.style = UI_CENTER;

    g.framel.generic.type_ = MTYPE_BITMAP;
    g.framel.generic.name = GRAPHICSOPTIONS_FRAMEL as *mut c_char;
    g.framel.generic.flags = QMF_INACTIVE;
    g.framel.generic.x = 0;
    g.framel.generic.y = 78;
    g.framel.width = 256;
    g.framel.height = 329;

    g.framer.generic.type_ = MTYPE_BITMAP;
    g.framer.generic.name = GRAPHICSOPTIONS_FRAMER as *mut c_char;
    g.framer.generic.flags = QMF_INACTIVE;
    g.framer.generic.x = 376;
    g.framer.generic.y = 76;
    g.framer.width = 256;
    g.framer.height = 334;

    GraphicsOptions_Tab(&mut g.graphics, QMF_RIGHT_JUSTIFY, ID_GRAPHICS, 240 - 2 * PROP_HEIGHT, c!("GRAPHICS"));
    GraphicsOptions_Tab(
        &mut g.display,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_DISPLAY,
        240 - PROP_HEIGHT,
        c!("DISPLAY"),
    );
    GraphicsOptions_Tab(&mut g.sound, QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS, ID_SOUND, 240, c!("SOUND"));
    GraphicsOptions_Tab(
        &mut g.network,
        QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS,
        ID_NETWORK,
        240 + PROP_HEIGHT,
        c!("NETWORK"),
    );

    let mut y = 240 - 6 * (BIGCHAR_HEIGHT + 2);
    GraphicsOptions_Spin(&mut g.list, c!("Graphics Settings:"), y, s_graphics_options_names.as_ptr() as _);
    g.list.generic.callback = Some(GraphicsOptions_Event);
    g.list.generic.id = ID_LIST;
    y += 2 * (BIGCHAR_HEIGHT + 2);

    GraphicsOptions_Spin(&mut g.driver, c!("GL Driver:"), y, s_driver_names.as_ptr() as _);
    g.driver.curvalue = (ui.uis.glconfig.driverType == GLDRV_VOODOO) as c_int;
    y += BIGCHAR_HEIGHT + 2;

    // references/modifies "r_allowExtensions"
    GraphicsOptions_Spin(&mut g.allow_extensions, c!("GL Extensions:"), y, enabled_names.as_ptr() as _);
    y += BIGCHAR_HEIGHT + 2;

    // references/modifies "r_mode"
    GraphicsOptions_Spin(&mut g.mode, c!("Video Mode:"), y, resolutions.as_ptr() as _);
    g.mode.generic.callback = Some(GraphicsOptions_Event);
    g.mode.generic.id = ID_MODE;
    y += BIGCHAR_HEIGHT + 2;

    // references "r_colorbits"
    GraphicsOptions_Spin(&mut g.colordepth, c!("Color Depth:"), y, colordepth_names.as_ptr() as _);
    y += BIGCHAR_HEIGHT + 2;

    // references/modifies "r_fullscreen"
    GraphicsOptions_Spin(&mut g.fs, c!("Fullscreen:"), y, enabled_names.as_ptr() as _);
    y += BIGCHAR_HEIGHT + 2;

    // references/modifies "r_vertexLight"
    GraphicsOptions_Spin(&mut g.lighting, c!("Lighting:"), y, lighting_names.as_ptr() as _);
    y += BIGCHAR_HEIGHT + 2;

    // references/modifies "r_lodBias" & "subdivisions"
    GraphicsOptions_Spin(&mut g.geometry, c!("Geometric Detail:"), y, quality_names.as_ptr() as _);
    y += BIGCHAR_HEIGHT + 2;

    // references/modifies "r_picmip"
    g.tq.generic.type_ = MTYPE_SLIDER;
    g.tq.generic.name = c!("Texture Detail:") as *mut c_char;
    g.tq.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    g.tq.generic.x = 400;
    g.tq.generic.y = y;
    g.tq.minvalue = 0.0;
    g.tq.maxvalue = 3.0;
    g.tq.generic.callback = Some(GraphicsOptions_TQEvent);
    y += BIGCHAR_HEIGHT + 2;

    // references/modifies "r_textureBits"
    GraphicsOptions_Spin(&mut g.texturebits, c!("Texture Quality:"), y, tq_names.as_ptr() as _);
    y += BIGCHAR_HEIGHT + 2;

    // references/modifies "r_textureMode"
    GraphicsOptions_Spin(&mut g.filter, c!("Texture Filter:"), y, filter_names.as_ptr() as _);
    y += 2 * BIGCHAR_HEIGHT;

    g.driverinfo.generic.type_ = MTYPE_PTEXT;
    g.driverinfo.generic.flags = QMF_CENTER_JUSTIFY | QMF_PULSEIFFOCUS;
    g.driverinfo.generic.callback = Some(GraphicsOptions_Event);
    g.driverinfo.generic.id = ID_DRIVERINFO;
    g.driverinfo.generic.x = 320;
    g.driverinfo.generic.y = y;
    g.driverinfo.string = c!("Driver Info") as *mut c_char;
    g.driverinfo.style = UI_CENTER | UI_SMALLFONT;
    g.driverinfo.color = color_red.as_ptr().cast_mut();

    g.back.generic.type_ = MTYPE_BITMAP;
    g.back.generic.name = GRAPHICSOPTIONS_BACK0 as *mut c_char;
    g.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    g.back.generic.callback = Some(GraphicsOptions_Event);
    g.back.generic.id = ID_BACK2;
    g.back.generic.x = 0;
    g.back.generic.y = 480 - 64;
    g.back.width = 128;
    g.back.height = 64;
    g.back.focuspic = GRAPHICSOPTIONS_BACK1 as *mut c_char;

    g.apply.generic.type_ = MTYPE_BITMAP;
    g.apply.generic.name = GRAPHICSOPTIONS_ACCEPT0 as *mut c_char;
    g.apply.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_HIDDEN | QMF_INACTIVE;
    g.apply.generic.callback = Some(GraphicsOptions_ApplyChanges);
    g.apply.generic.x = 640;
    g.apply.generic.y = 480 - 64;
    g.apply.width = 128;
    g.apply.height = 64;
    g.apply.focuspic = GRAPHICSOPTIONS_ACCEPT1 as *mut c_char;

    Menu_AddItem(&mut g.menu, addr_of_mut!(g.banner) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.framel) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.framer) as *mut c_void);

    Menu_AddItem(&mut g.menu, addr_of_mut!(g.graphics) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.display) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.sound) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.network) as *mut c_void);

    Menu_AddItem(&mut g.menu, addr_of_mut!(g.list) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.driver) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.allow_extensions) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.mode) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.colordepth) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.fs) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.lighting) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.geometry) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.tq) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.texturebits) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.filter) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.driverinfo) as *mut c_void);

    Menu_AddItem(&mut g.menu, addr_of_mut!(g.back) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.apply) as *mut c_void);

    GraphicsOptions_SetMenuItems(s_graphicsoptions);
    GraphicsOptions_GetInitialVideo(s_graphicsoptions);

    if ui.uis.glconfig.driverType == GLDRV_ICD && ui.uis.glconfig.hardwareType == GLHW_3DFX_2D3D {
        g.driver.generic.flags |= QMF_HIDDEN | QMF_INACTIVE;
    }

    s_graphicsoptions_box
}

/*
=================
GraphicsOptions_Cache
=================
*/
pub unsafe fn GraphicsOptions_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(GRAPHICSOPTIONS_FRAMEL));
    trap_R_RegisterShaderNoMip(cstr_ptr(GRAPHICSOPTIONS_FRAMER));
    trap_R_RegisterShaderNoMip(cstr_ptr(GRAPHICSOPTIONS_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(GRAPHICSOPTIONS_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(GRAPHICSOPTIONS_ACCEPT0));
    trap_R_RegisterShaderNoMip(cstr_ptr(GRAPHICSOPTIONS_ACCEPT1));
}

/*
=================
UI_GraphicsOptionsMenu
=================
*/
pub unsafe fn UI_GraphicsOptionsMenu(ui: &mut Ui) {
    let mut s_graphicsoptions_box = GraphicsOptions_MenuInit(ui);
    let s_graphicsoptions: *mut graphicsoptions_t = &raw mut *s_graphicsoptions_box;
    UI_PushMenu(ui, Menu::from(s_graphicsoptions_box));
    Menu_SetCursorToItem(
        ui,
        addr_of_mut!((*s_graphicsoptions).menu),
        addr_of_mut!((*s_graphicsoptions).graphics) as *mut c_void,
    );
}
