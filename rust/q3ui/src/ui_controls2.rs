//! ui_controls2.c: the controls menu (key bindings and mouse/joystick
//! settings, with the animated player model).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::ffi::CStr;

/*
=======================================================================

CONTROLS MENU

=======================================================================
*/

const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");
const ART_FRAMEL: *const c_char = c!("menu/art/frame2_l");
const ART_FRAMER: *const c_char = c!("menu/art/frame1_r");

#[repr(C)]
#[derive(Copy, Clone)]
struct bind_t {
    command: *mut c_char,
    label: *mut c_char,
    id: c_int,
    anim: c_int,
    defaultbind1: c_int,
    defaultbind2: c_int,
    bind1: c_int,
    bind2: c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct configcvar_t {
    name: *mut c_char,
    defaultvalue: f32,
    value: f32,
}

// control sections
const C_MOVEMENT: c_int = 0;
const C_LOOKING: c_int = 1;
const C_WEAPONS: c_int = 2;
const C_MISC: c_int = 3;
const C_MAX: c_int = 4;

const ID_MOVEMENT: c_int = 100;
const ID_LOOKING: c_int = 101;
const ID_WEAPONS: c_int = 102;
const ID_MISC: c_int = 103;
const ID_DEFAULTS: c_int = 104;
const ID_BACK: c_int = 105;
const ID_SAVEANDEXIT: c_int = 106;
const ID_EXIT: c_int = 107;

// bindable actions
const ID_SHOWSCORES: c_int = 0;
const ID_USEITEM: c_int = 1;
const ID_SPEED: c_int = 2;
const ID_FORWARD: c_int = 3;
const ID_BACKPEDAL: c_int = 4;
const ID_MOVELEFT: c_int = 5;
const ID_MOVERIGHT: c_int = 6;
const ID_MOVEUP: c_int = 7;
const ID_MOVEDOWN: c_int = 8;
const ID_LEFT: c_int = 9;
const ID_RIGHT: c_int = 10;
const ID_STRAFE: c_int = 11;
const ID_LOOKUP: c_int = 12;
const ID_LOOKDOWN: c_int = 13;
const ID_MOUSELOOK: c_int = 14;
const ID_CENTERVIEW: c_int = 15;
const ID_ZOOMVIEW: c_int = 16;
const ID_WEAPON1: c_int = 17;
const ID_WEAPON2: c_int = 18;
const ID_WEAPON3: c_int = 19;
const ID_WEAPON4: c_int = 20;
const ID_WEAPON5: c_int = 21;
const ID_WEAPON6: c_int = 22;
const ID_WEAPON7: c_int = 23;
const ID_WEAPON8: c_int = 24;
const ID_WEAPON9: c_int = 25;
const ID_ATTACK: c_int = 26;
const ID_WEAPPREV: c_int = 27;
const ID_WEAPNEXT: c_int = 28;
const ID_GESTURE: c_int = 29;
const ID_CHAT: c_int = 30;
const ID_CHAT2: c_int = 31;
const ID_CHAT3: c_int = 32;
const ID_CHAT4: c_int = 33;

// all others
const ID_FREELOOK: c_int = 34;
const ID_INVERTMOUSE: c_int = 35;
const ID_ALWAYSRUN: c_int = 36;
const ID_AUTOSWITCH: c_int = 37;
const ID_MOUSESPEED: c_int = 38;
const ID_JOYENABLE: c_int = 39;
const ID_JOYTHRESHOLD: c_int = 40;
const ID_SMOOTHMOUSE: c_int = 41;

const ANIM_IDLE: c_int = 0;
const ANIM_RUN: c_int = 1;
const ANIM_WALK: c_int = 2;
const ANIM_BACK: c_int = 3;
const ANIM_JUMP: c_int = 4;
const ANIM_CROUCH: c_int = 5;
const ANIM_STEPLEFT: c_int = 6;
const ANIM_STEPRIGHT: c_int = 7;
const ANIM_TURNLEFT: c_int = 8;
const ANIM_TURNRIGHT: c_int = 9;
const ANIM_LOOKUP: c_int = 10;
const ANIM_LOOKDOWN: c_int = 11;
const ANIM_WEAPON1: c_int = 12;
const ANIM_WEAPON2: c_int = 13;
const ANIM_WEAPON3: c_int = 14;
const ANIM_WEAPON4: c_int = 15;
const ANIM_WEAPON5: c_int = 16;
const ANIM_WEAPON6: c_int = 17;
const ANIM_WEAPON7: c_int = 18;
const ANIM_WEAPON8: c_int = 19;
const ANIM_WEAPON9: c_int = 20;
const ANIM_WEAPON10: c_int = 21;
const ANIM_ATTACK: c_int = 22;
const ANIM_GESTURE: c_int = 23;
const ANIM_DIE: c_int = 24;
const ANIM_CHAT: c_int = 25;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct controls_t {
    pub menu: menuframework_s,
    /// the C's g_bindings and g_configcvars (refilled at each init) and
    /// Controls_MenuInit's playername
    bindings: [bind_t; 35],
    configcvars: [configcvar_t; 9],
    playername: [c_char; 32],
    banner: menutext_s,
    framel: menubitmap_s,
    framer: menubitmap_s,
    player: menubitmap_s,

    movement: menutext_s,
    looking: menutext_s,
    weapons: menutext_s,
    misc: menutext_s,

    walkforward: menuaction_s,
    backpedal: menuaction_s,
    stepleft: menuaction_s,
    stepright: menuaction_s,
    moveup: menuaction_s,
    movedown: menuaction_s,
    turnleft: menuaction_s,
    turnright: menuaction_s,
    sidestep: menuaction_s,
    run: menuaction_s,
    machinegun: menuaction_s,
    chainsaw: menuaction_s,
    shotgun: menuaction_s,
    grenadelauncher: menuaction_s,
    rocketlauncher: menuaction_s,
    lightning: menuaction_s,
    railgun: menuaction_s,
    plasma: menuaction_s,
    bfg: menuaction_s,
    attack: menuaction_s,
    prevweapon: menuaction_s,
    nextweapon: menuaction_s,
    lookup: menuaction_s,
    lookdown: menuaction_s,
    mouselook: menuaction_s,
    freelook: menuradiobutton_s,
    centerview: menuaction_s,
    zoomview: menuaction_s,
    gesture: menuaction_s,
    invertmouse: menuradiobutton_s,
    sensitivity: menuslider_s,
    smoothmouse: menuradiobutton_s,
    alwaysrun: menuradiobutton_s,
    showscores: menuaction_s,
    autoswitch: menuradiobutton_s,
    useitem: menuaction_s,
    playerinfo: playerInfo_t,
    changesmade: qboolean,
    chat: menuaction_s,
    chat2: menuaction_s,
    chat3: menuaction_s,
    chat4: menuaction_s,
    joyenable: menuradiobutton_s,
    joythreshold: menuslider_s,
    section: c_int,
    waitingforkey: qboolean,
    playerModel: [c_char; 64],
    playerViewangles: vec3_t,
    playerMoveangles: vec3_t,
    playerLegs: c_int,
    playerTorso: c_int,
    playerWeapon: c_int,
    playerChat: qboolean,

    back: menubitmap_s,
    name: menutext_s,
}

static controls_binding_color: vec4_t = [1.00, 0.43, 0.00, 1.00]; // bk: Win32 C4305

const fn bind(command: &'static CStr, label: &'static CStr, id: c_int, anim: c_int, defaultbind1: c_int) -> bind_t {
    bind_t {
        command: command.as_ptr() as *mut c_char,
        label: label.as_ptr() as *mut c_char,
        id,
        anim,
        defaultbind1,
        defaultbind2: -1,
        bind1: -1,
        bind2: -1,
    }
}

/// g_bindings' starting values: controls_t::bindings is a copy, its
/// bind1/bind2 filled by Controls_GetConfig
const G_BINDINGS: [bind_t; 35] = [
    bind(c"+scores", c"show scores", ID_SHOWSCORES, ANIM_IDLE, K_TAB as c_int),
    bind(c"+button2", c"use item", ID_USEITEM, ANIM_IDLE, K_ENTER as c_int),
    bind(c"+speed", c"run / walk", ID_SPEED, ANIM_RUN, K_SHIFT as c_int),
    bind(c"+forward", c"walk forward", ID_FORWARD, ANIM_WALK, K_UPARROW as c_int),
    bind(c"+back", c"backpedal", ID_BACKPEDAL, ANIM_BACK, K_DOWNARROW as c_int),
    bind(c"+moveleft", c"step left", ID_MOVELEFT, ANIM_STEPLEFT, b',' as c_int),
    bind(c"+moveright", c"step right", ID_MOVERIGHT, ANIM_STEPRIGHT, b'.' as c_int),
    bind(c"+moveup", c"up / jump", ID_MOVEUP, ANIM_JUMP, K_SPACE as c_int),
    bind(c"+movedown", c"down / crouch", ID_MOVEDOWN, ANIM_CROUCH, b'c' as c_int),
    bind(c"+left", c"turn left", ID_LEFT, ANIM_TURNLEFT, K_LEFTARROW as c_int),
    bind(c"+right", c"turn right", ID_RIGHT, ANIM_TURNRIGHT, K_RIGHTARROW as c_int),
    bind(c"+strafe", c"sidestep / turn", ID_STRAFE, ANIM_IDLE, K_ALT as c_int),
    bind(c"+lookup", c"look up", ID_LOOKUP, ANIM_LOOKUP, K_PGDN as c_int),
    bind(c"+lookdown", c"look down", ID_LOOKDOWN, ANIM_LOOKDOWN, K_DEL as c_int),
    bind(c"+mlook", c"mouse look", ID_MOUSELOOK, ANIM_IDLE, b'/' as c_int),
    bind(c"centerview", c"center view", ID_CENTERVIEW, ANIM_IDLE, K_END as c_int),
    bind(c"+zoom", c"zoom view", ID_ZOOMVIEW, ANIM_IDLE, -1),
    bind(c"weapon 1", c"gauntlet", ID_WEAPON1, ANIM_WEAPON1, b'1' as c_int),
    bind(c"weapon 2", c"machinegun", ID_WEAPON2, ANIM_WEAPON2, b'2' as c_int),
    bind(c"weapon 3", c"shotgun", ID_WEAPON3, ANIM_WEAPON3, b'3' as c_int),
    bind(c"weapon 4", c"grenade launcher", ID_WEAPON4, ANIM_WEAPON4, b'4' as c_int),
    bind(c"weapon 5", c"rocket launcher", ID_WEAPON5, ANIM_WEAPON5, b'5' as c_int),
    bind(c"weapon 6", c"lightning", ID_WEAPON6, ANIM_WEAPON6, b'6' as c_int),
    bind(c"weapon 7", c"railgun", ID_WEAPON7, ANIM_WEAPON7, b'7' as c_int),
    bind(c"weapon 8", c"plasma gun", ID_WEAPON8, ANIM_WEAPON8, b'8' as c_int),
    bind(c"weapon 9", c"BFG", ID_WEAPON9, ANIM_WEAPON9, b'9' as c_int),
    bind(c"+attack", c"attack", ID_ATTACK, ANIM_ATTACK, K_CTRL as c_int),
    bind(c"weapprev", c"prev weapon", ID_WEAPPREV, ANIM_IDLE, b'[' as c_int),
    bind(c"weapnext", c"next weapon", ID_WEAPNEXT, ANIM_IDLE, b']' as c_int),
    bind(c"+button3", c"gesture", ID_GESTURE, ANIM_GESTURE, K_MOUSE3 as c_int),
    bind(c"messagemode", c"chat", ID_CHAT, ANIM_CHAT, b't' as c_int),
    bind(c"messagemode2", c"chat - team", ID_CHAT2, ANIM_CHAT, -1),
    bind(c"messagemode3", c"chat - target", ID_CHAT3, ANIM_CHAT, -1),
    bind(c"messagemode4", c"chat - attacker", ID_CHAT4, ANIM_CHAT, -1),
    bind_t {
        command: null_mut(),
        label: null_mut(),
        id: 0,
        anim: 0,
        defaultbind1: -1,
        defaultbind2: -1,
        bind1: -1,
        bind2: -1,
    },
];

const fn cvar(name: &'static CStr) -> configcvar_t {
    configcvar_t { name: name.as_ptr() as *mut c_char, defaultvalue: 0.0, value: 0.0 }
}

/// g_configcvars' starting values: controls_t::configcvars is a copy,
/// filled by Controls_InitCvars
const G_CONFIGCVARS: [configcvar_t; 9] = [
    cvar(c"cl_run"),
    cvar(c"m_pitch"),
    cvar(c"cg_autoswitch"),
    cvar(c"sensitivity"),
    cvar(c"in_joystick"),
    cvar(c"joy_threshold"),
    cvar(c"m_filter"),
    cvar(c"cl_freelook"),
    configcvar_t { name: null_mut(), defaultvalue: 0.0, value: 0.0 },
];

/// g_controls: each section's items (g_movement_controls,
/// g_looking_controls, g_weapons_controls, g_misc_controls), null-terminated
/// as the C's tables
unsafe fn g_controls(s: *mut controls_t) -> [Vec<*mut menucommon_s>; 4] {
    macro_rules! items {
        ($($f:ident),*) => {
            vec![$(&raw mut (*s).$f as *mut menucommon_s,)* null_mut()]
        };
    }
    [
        items!(
            alwaysrun,
            run,
            walkforward,
            backpedal,
            stepleft,
            stepright,
            moveup,
            movedown,
            turnleft,
            turnright,
            sidestep
        ),
        items!(
            sensitivity,
            smoothmouse,
            invertmouse,
            lookup,
            lookdown,
            mouselook,
            freelook,
            centerview,
            zoomview,
            joyenable,
            joythreshold
        ),
        items!(
            attack,
            nextweapon,
            prevweapon,
            autoswitch,
            chainsaw,
            machinegun,
            shotgun,
            grenadelauncher,
            rocketlauncher,
            lightning,
            railgun,
            plasma,
            bfg
        ),
        items!(showscores, useitem, gesture, chat, chat2, chat3, chat4),
    ]
}

/*
=================
Controls_InitCvars
=================
*/
unsafe fn Controls_InitCvars(s_controls: *mut controls_t) {
    let mut cvarptr = (*s_controls).configcvars.as_mut_ptr();
    loop {
        let c = &mut *cvarptr;
        if c.name.is_null() {
            break;
        }

        // get current value
        c.value = trap_Cvar_VariableValue(cstr_ptr(c.name));

        // get default value
        trap_Cvar_Reset(cstr_ptr(c.name));
        c.defaultvalue = trap_Cvar_VariableValue(cstr_ptr(c.name));

        // restore current value
        trap_Cvar_SetValue(cstr_ptr(c.name), c.value);
        cvarptr = cvarptr.add(1);
    }
}

/*
=================
Controls_GetCvarDefault
=================
*/
unsafe fn Controls_GetCvarDefault(s_controls: *mut controls_t, name: *const c_char) -> f32 {
    let mut cvarptr = (*s_controls).configcvars.as_mut_ptr();
    loop {
        if (*cvarptr).name.is_null() {
            return 0.0;
        }

        if strcmp((*cvarptr).name, name) == 0 {
            break;
        }
        cvarptr = cvarptr.add(1);
    }

    (*cvarptr).defaultvalue
}

/*
=================
Controls_GetCvarValue
=================
*/
unsafe fn Controls_GetCvarValue(s_controls: *mut controls_t, name: *const c_char) -> f32 {
    let mut cvarptr = (*s_controls).configcvars.as_mut_ptr();
    loop {
        if (*cvarptr).name.is_null() {
            return 0.0;
        }

        if strcmp((*cvarptr).name, name) == 0 {
            break;
        }
        cvarptr = cvarptr.add(1);
    }

    (*cvarptr).value
}

/*
=================
Controls_UpdateModel
=================
*/
unsafe fn Controls_UpdateModel(ui: &mut Ui, s_controls: *mut controls_t, anim: c_int) {
    let s = &mut *addr_of_mut!((*s_controls));

    VectorClear(s.playerViewangles.as_mut_ptr());
    VectorClear(s.playerMoveangles.as_mut_ptr());
    s.playerViewangles[YAW] = (180 - 30) as f32;
    s.playerMoveangles[YAW] = s.playerViewangles[YAW];
    s.playerLegs = LEGS_IDLE;
    s.playerTorso = TORSO_STAND;
    s.playerWeapon = -1;
    s.playerChat = qfalse;

    match anim {
        ANIM_RUN => s.playerLegs = LEGS_RUN,

        ANIM_WALK => s.playerLegs = LEGS_WALK,

        ANIM_BACK => s.playerLegs = LEGS_BACK,

        ANIM_JUMP => s.playerLegs = LEGS_JUMP,

        ANIM_CROUCH => s.playerLegs = LEGS_IDLECR,

        ANIM_TURNLEFT => s.playerViewangles[YAW] += 90.0,

        ANIM_TURNRIGHT => s.playerViewangles[YAW] -= 90.0,

        ANIM_STEPLEFT => {
            s.playerLegs = LEGS_WALK;
            s.playerMoveangles[YAW] = s.playerViewangles[YAW] + 90.0;
        }

        ANIM_STEPRIGHT => {
            s.playerLegs = LEGS_WALK;
            s.playerMoveangles[YAW] = s.playerViewangles[YAW] - 90.0;
        }

        ANIM_LOOKUP => s.playerViewangles[PITCH] = -45.0,

        ANIM_LOOKDOWN => s.playerViewangles[PITCH] = 45.0,

        ANIM_WEAPON1 => s.playerWeapon = WP_GAUNTLET,

        ANIM_WEAPON2 => s.playerWeapon = WP_MACHINEGUN,

        ANIM_WEAPON3 => s.playerWeapon = WP_SHOTGUN,

        ANIM_WEAPON4 => s.playerWeapon = WP_GRENADE_LAUNCHER,

        ANIM_WEAPON5 => s.playerWeapon = WP_ROCKET_LAUNCHER,

        ANIM_WEAPON6 => s.playerWeapon = WP_LIGHTNING,

        ANIM_WEAPON7 => s.playerWeapon = WP_RAILGUN,

        ANIM_WEAPON8 => s.playerWeapon = WP_PLASMAGUN,

        ANIM_WEAPON9 => s.playerWeapon = WP_BFG,

        ANIM_WEAPON10 => s.playerWeapon = WP_GRAPPLING_HOOK,

        ANIM_ATTACK => s.playerTorso = TORSO_ATTACK,

        ANIM_GESTURE => s.playerTorso = TORSO_GESTURE,

        ANIM_DIE => {
            s.playerLegs = BOTH_DEATH1;
            s.playerTorso = BOTH_DEATH1;
            s.playerWeapon = WP_NONE;
        }

        ANIM_CHAT => s.playerChat = qtrue,

        _ => {}
    }

    UI_PlayerInfo_SetInfo(
        ui,
        &mut s.playerinfo,
        s.playerLegs,
        s.playerTorso,
        s.playerViewangles.as_mut_ptr(),
        s.playerMoveangles.as_mut_ptr(),
        s.playerWeapon,
        s.playerChat,
    );
}

/*
=================
Controls_Update
=================
*/
unsafe fn Controls_Update(s_controls: *mut controls_t) {
    let s = &mut *addr_of_mut!((*s_controls));
    let mut controls: *const *mut menucommon_s;
    let mut control: *mut menucommon_s;
    let mut j: c_int;
    let g_controls = g_controls(s_controls);

    // disable all controls in all groups
    for i in 0..C_MAX as usize {
        controls = g_controls[i].as_ptr();
        // bk001204 - parentheses
        j = 0;
        loop {
            control = *controls.offset(j as isize);
            if control.is_null() {
                break;
            }
            (*control).flags |= QMF_HIDDEN | QMF_INACTIVE;
            j += 1;
        }
    }

    controls = g_controls[s.section as usize].as_ptr();

    // enable controls in active group (and count number of items for vertical centering)
    // bk001204 - parentheses
    j = 0;
    loop {
        control = *controls.offset(j as isize);
        if control.is_null() {
            break;
        }
        (*control).flags &= !(QMF_GRAYED | QMF_HIDDEN | QMF_INACTIVE);
        j += 1;
    }

    // position controls
    let mut y = (SCREEN_HEIGHT - j * SMALLCHAR_HEIGHT) / 2;
    // bk001204 - parentheses
    j = 0;
    loop {
        control = *controls.offset(j as isize);
        if control.is_null() {
            break;
        }
        (*control).x = 320;
        (*control).y = y;
        (*control).left = 320 - 19 * SMALLCHAR_WIDTH;
        (*control).right = 320 + 21 * SMALLCHAR_WIDTH;
        (*control).top = y;
        (*control).bottom = y + SMALLCHAR_HEIGHT;
        j += 1;
        y += SMALLCHAR_HEIGHT;
    }

    if s.waitingforkey != 0 {
        // disable everybody
        for i in 0..s.menu.nitems {
            (*(s.menu.items[i as usize] as *mut menucommon_s)).flags |= QMF_GRAYED;
        }

        // enable action item
        (*(*s.menu.items.as_ptr().offset(s.menu.cursor as isize) as *mut menucommon_s)).flags &= !QMF_GRAYED;

        // don't gray out player's name
        s.name.generic.flags &= !QMF_GRAYED;

        return;
    }

    // enable everybody
    for i in 0..s.menu.nitems {
        (*(s.menu.items[i as usize] as *mut menucommon_s)).flags &= !QMF_GRAYED;
    }

    // makes sure flags are right on the group selection controls
    s.looking.generic.flags &= !(QMF_GRAYED | QMF_HIGHLIGHT | QMF_HIGHLIGHT_IF_FOCUS);
    s.movement.generic.flags &= !(QMF_GRAYED | QMF_HIGHLIGHT | QMF_HIGHLIGHT_IF_FOCUS);
    s.weapons.generic.flags &= !(QMF_GRAYED | QMF_HIGHLIGHT | QMF_HIGHLIGHT_IF_FOCUS);
    s.misc.generic.flags &= !(QMF_GRAYED | QMF_HIGHLIGHT | QMF_HIGHLIGHT_IF_FOCUS);

    s.looking.generic.flags |= QMF_PULSEIFFOCUS;
    s.movement.generic.flags |= QMF_PULSEIFFOCUS;
    s.weapons.generic.flags |= QMF_PULSEIFFOCUS;
    s.misc.generic.flags |= QMF_PULSEIFFOCUS;

    // set buttons
    match s.section {
        C_MOVEMENT => {
            s.movement.generic.flags &= !QMF_PULSEIFFOCUS;
            s.movement.generic.flags |= QMF_HIGHLIGHT | QMF_HIGHLIGHT_IF_FOCUS;
        }

        C_LOOKING => {
            s.looking.generic.flags &= !QMF_PULSEIFFOCUS;
            s.looking.generic.flags |= QMF_HIGHLIGHT | QMF_HIGHLIGHT_IF_FOCUS;
        }

        C_WEAPONS => {
            s.weapons.generic.flags &= !QMF_PULSEIFFOCUS;
            s.weapons.generic.flags |= QMF_HIGHLIGHT | QMF_HIGHLIGHT_IF_FOCUS;
        }

        C_MISC => {
            s.misc.generic.flags &= !QMF_PULSEIFFOCUS;
            s.misc.generic.flags |= QMF_HIGHLIGHT | QMF_HIGHLIGHT_IF_FOCUS;
        }
        _ => {}
    }
}

/*
=================
Controls_DrawKeyBinding
=================
*/
unsafe fn Controls_DrawKeyBinding(ui: &mut Ui, self_: *mut c_void) {
    let s_controls: *mut controls_t = ui.menu::<controls_t>();
    let mut name: [c_char; 32] = [0; 32];
    let mut name2: [c_char; 32] = [0; 32];

    let a = &mut *(self_ as *mut menuaction_s);

    let x = a.generic.x;
    let y = a.generic.y;

    let c = Menu_ItemAtCursor(a.generic.parent) == self_;

    let b = &*((*s_controls).bindings.as_ptr()).offset(a.generic.id as isize);
    let b1 = b.bind1;
    if b1 == -1 {
        strcpy(name.as_mut_ptr(), c!("???"));
    } else {
        trap_Key_KeynumToStringBuf(b1, &mut name[..32]);
        Q_strupr(name.as_mut_ptr());

        let b2 = b.bind2;
        if b2 != -1 {
            trap_Key_KeynumToStringBuf(b2, &mut name2[..32]);
            Q_strupr(name2.as_mut_ptr());

            strcat(name.as_mut_ptr(), c!(" or "));
            strcat(name.as_mut_ptr(), name2.as_ptr());
        }
    }

    if c {
        UI_FillRect(
            ui,
            a.generic.left as f32,
            a.generic.top as f32,
            (a.generic.right - a.generic.left + 1) as f32,
            (a.generic.bottom - a.generic.top + 1) as f32,
            listbar_color.as_ptr(),
        );

        UI_DrawString(
            ui,
            x - SMALLCHAR_WIDTH,
            y,
            b.label,
            UI_RIGHT | UI_SMALLFONT,
            text_color_highlight.as_ptr().cast_mut(),
        );
        UI_DrawString(
            ui,
            x + SMALLCHAR_WIDTH,
            y,
            name.as_ptr(),
            UI_LEFT | UI_SMALLFONT | UI_PULSE,
            text_color_highlight.as_ptr().cast_mut(),
        );

        if (*s_controls).waitingforkey != 0 {
            UI_DrawChar(
                ui,
                x,
                y,
                b'=' as c_int,
                UI_CENTER | UI_BLINK | UI_SMALLFONT,
                text_color_highlight.as_ptr().cast_mut(),
            );
            UI_DrawString(
                ui,
                c_dtoi(SCREEN_WIDTH as f64 * 0.50),
                c_dtoi(SCREEN_HEIGHT as f64 * 0.80),
                c!("Waiting for new key ... ESCAPE to cancel"),
                UI_SMALLFONT | UI_CENTER | UI_PULSE,
                colorWhite.as_ptr().cast_mut(),
            );
        } else {
            UI_DrawChar(ui, x, y, 13, UI_CENTER | UI_BLINK | UI_SMALLFONT, text_color_highlight.as_ptr().cast_mut());
            UI_DrawString(
                ui,
                c_dtoi(SCREEN_WIDTH as f64 * 0.50),
                c_dtoi(SCREEN_HEIGHT as f64 * 0.78),
                c!("Press ENTER or CLICK to change"),
                UI_SMALLFONT | UI_CENTER,
                colorWhite.as_ptr().cast_mut(),
            );
            UI_DrawString(
                ui,
                c_dtoi(SCREEN_WIDTH as f64 * 0.50),
                c_dtoi(SCREEN_HEIGHT as f64 * 0.82),
                c!("Press BACKSPACE to clear"),
                UI_SMALLFONT | UI_CENTER,
                colorWhite.as_ptr().cast_mut(),
            );
        }
    } else if a.generic.flags & QMF_GRAYED != 0 {
        UI_DrawString(
            ui,
            x - SMALLCHAR_WIDTH,
            y,
            b.label,
            UI_RIGHT | UI_SMALLFONT,
            text_color_disabled.as_ptr().cast_mut(),
        );
        UI_DrawString(
            ui,
            x + SMALLCHAR_WIDTH,
            y,
            name.as_ptr(),
            UI_LEFT | UI_SMALLFONT,
            text_color_disabled.as_ptr().cast_mut(),
        );
    } else {
        UI_DrawString(
            ui,
            x - SMALLCHAR_WIDTH,
            y,
            b.label,
            UI_RIGHT | UI_SMALLFONT,
            controls_binding_color.as_ptr().cast_mut(),
        );
        UI_DrawString(
            ui,
            x + SMALLCHAR_WIDTH,
            y,
            name.as_ptr(),
            UI_LEFT | UI_SMALLFONT,
            controls_binding_color.as_ptr().cast_mut(),
        );
    }
}

/*
=================
Controls_StatusBar
=================
*/
unsafe fn Controls_StatusBar(ui: &mut Ui, _self: *mut c_void) {
    UI_DrawString(
        ui,
        c_dtoi(SCREEN_WIDTH as f64 * 0.50),
        c_dtoi(SCREEN_HEIGHT as f64 * 0.80),
        c!("Use Arrow Keys or CLICK to change"),
        UI_SMALLFONT | UI_CENTER,
        colorWhite.as_ptr().cast_mut(),
    );
}

/*
=================
Controls_DrawPlayer
=================
*/
unsafe fn Controls_DrawPlayer(ui: &mut Ui, self_: *mut c_void) {
    let s_controls: *mut controls_t = ui.menu::<controls_t>();
    let mut buf: [c_char; MAX_QPATH as usize] = [0; MAX_QPATH as usize];

    trap_Cvar_VariableStringBuffer(c"model", &mut buf);
    if strcmp(buf.as_ptr(), (*s_controls).playerModel.as_ptr()) != 0 {
        UI_PlayerInfo_SetModel(addr_of_mut!((*s_controls).playerinfo), buf.as_ptr());
        strcpy(addr_of_mut!((*s_controls).playerModel) as *mut c_char, buf.as_ptr());
        Controls_UpdateModel(ui, s_controls, ANIM_IDLE);
    }

    let b = &*(self_ as *mut menubitmap_s);
    UI_DrawPlayer(
        ui,
        b.generic.x as f32,
        b.generic.y as f32,
        b.width as f32,
        b.height as f32,
        addr_of_mut!((*s_controls).playerinfo),
        ui.uis.realtime / 2,
    );
}

/*
=================
Controls_GetKeyAssignment
=================
*/
unsafe fn Controls_GetKeyAssignment(command: *const c_char, twokeys: *mut c_int) {
    let mut b: [c_char; 256] = [0; 256];

    *twokeys.add(1) = -1;
    *twokeys = -1;
    let mut count: c_int = 0;

    for j in 0..256 {
        trap_Key_GetBindingBuf(j, &mut b[..256]);
        if b[0] == 0 {
            continue;
        }
        if Q_stricmp(b.as_ptr(), command) == 0 {
            *twokeys.offset(count as isize) = j;
            count += 1;
            if count == 2 {
                break;
            }
        }
    }
}

/*
=================
Controls_GetConfig
=================
*/
unsafe fn Controls_GetConfig(s_controls: *mut controls_t) {
    let s = &mut *addr_of_mut!((*s_controls));
    let mut twokeys: [c_int; 2] = [0; 2];

    // put the bindings into a local store
    let mut bindptr = (*s_controls).bindings.as_mut_ptr();

    // iterate each command, get its numeric binding
    loop {
        let b = &mut *bindptr;
        if b.label.is_null() {
            break;
        }

        Controls_GetKeyAssignment(b.command, twokeys.as_mut_ptr());

        b.bind1 = twokeys[0];
        b.bind2 = twokeys[1];
        bindptr = bindptr.add(1);
    }

    s.invertmouse.curvalue = (Controls_GetCvarValue(s_controls, c!("m_pitch")) < 0.0) as c_int;
    s.smoothmouse.curvalue = c_ftoi(UI_ClampCvar(0.0, 1.0, Controls_GetCvarValue(s_controls, c!("m_filter"))));
    s.alwaysrun.curvalue = c_ftoi(UI_ClampCvar(0.0, 1.0, Controls_GetCvarValue(s_controls, c!("cl_run"))));
    s.autoswitch.curvalue = c_ftoi(UI_ClampCvar(0.0, 1.0, Controls_GetCvarValue(s_controls, c!("cg_autoswitch"))));
    s.sensitivity.curvalue = UI_ClampCvar(2.0, 30.0, Controls_GetCvarValue(s_controls, c!("sensitivity")));
    s.joyenable.curvalue = c_ftoi(UI_ClampCvar(0.0, 1.0, Controls_GetCvarValue(s_controls, c!("in_joystick"))));
    s.joythreshold.curvalue = UI_ClampCvar(0.05, 0.75, Controls_GetCvarValue(s_controls, c!("joy_threshold")));
    s.freelook.curvalue = c_ftoi(UI_ClampCvar(0.0, 1.0, Controls_GetCvarValue(s_controls, c!("cl_freelook"))));
}

/*
=================
Controls_SetConfig
=================
*/
unsafe fn Controls_SetConfig(s_controls: *mut controls_t) {
    let s = &*addr_of!((*s_controls));

    // set the bindings from the local store
    let mut bindptr = (*s_controls).bindings.as_mut_ptr();

    // iterate each command, get its numeric binding
    loop {
        let b = &*bindptr;
        if b.label.is_null() {
            break;
        }

        if b.bind1 != -1 {
            trap_Key_SetBinding(b.bind1, cstr_ptr(b.command));

            if b.bind2 != -1 {
                trap_Key_SetBinding(b.bind2, cstr_ptr(b.command));
            }
        }
        bindptr = bindptr.add(1);
    }

    if s.invertmouse.curvalue != 0 {
        trap_Cvar_SetValue(c"m_pitch", -((trap_Cvar_VariableValue(c"m_pitch") as f64).abs()) as f32);
    } else {
        trap_Cvar_SetValue(c"m_pitch", (trap_Cvar_VariableValue(c"m_pitch") as f64).abs() as f32);
    }

    trap_Cvar_SetValue(c"m_filter", s.smoothmouse.curvalue as f32);
    trap_Cvar_SetValue(c"cl_run", s.alwaysrun.curvalue as f32);
    trap_Cvar_SetValue(c"cg_autoswitch", s.autoswitch.curvalue as f32);
    trap_Cvar_SetValue(c"sensitivity", s.sensitivity.curvalue);
    trap_Cvar_SetValue(c"in_joystick", s.joyenable.curvalue as f32);
    trap_Cvar_SetValue(c"joy_threshold", s.joythreshold.curvalue);
    trap_Cvar_SetValue(c"cl_freelook", s.freelook.curvalue as f32);
    trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"in_restart\n");
}

/*
=================
Controls_SetDefaults
=================
*/
unsafe fn Controls_SetDefaults(s_controls: *mut controls_t) {
    let s = &mut *addr_of_mut!((*s_controls));

    // set the bindings from the local store
    let mut bindptr = (*s_controls).bindings.as_mut_ptr();

    // iterate each command, set its default binding
    loop {
        let b = &mut *bindptr;
        if b.label.is_null() {
            break;
        }

        b.bind1 = b.defaultbind1;
        b.bind2 = b.defaultbind2;
        bindptr = bindptr.add(1);
    }

    s.invertmouse.curvalue = (Controls_GetCvarDefault(s_controls, c!("m_pitch")) < 0.0) as c_int;
    s.smoothmouse.curvalue = c_ftoi(Controls_GetCvarDefault(s_controls, c!("m_filter")));
    s.alwaysrun.curvalue = c_ftoi(Controls_GetCvarDefault(s_controls, c!("cl_run")));
    s.autoswitch.curvalue = c_ftoi(Controls_GetCvarDefault(s_controls, c!("cg_autoswitch")));
    s.sensitivity.curvalue = Controls_GetCvarDefault(s_controls, c!("sensitivity"));
    s.joyenable.curvalue = c_ftoi(Controls_GetCvarDefault(s_controls, c!("in_joystick")));
    s.joythreshold.curvalue = Controls_GetCvarDefault(s_controls, c!("joy_threshold"));
    s.freelook.curvalue = c_ftoi(Controls_GetCvarDefault(s_controls, c!("cl_freelook")));
}

/*
=================
Controls_MenuKey
=================
*/
unsafe fn Controls_MenuKey(ui: &mut Ui, mut key: c_int) -> sfxHandle_t {
    let s_controls: *mut controls_t = ui.menu::<controls_t>();
    let s = &mut *addr_of_mut!((*s_controls));
    let mut found = qfalse;

    'ignorekey: {
        if s.waitingforkey == 0 {
            match key as keyNum_t {
                K_BACKSPACE | K_DEL | K_KP_DEL => {
                    key = -1;
                }

                K_MOUSE2 | K_ESCAPE => {
                    if s.changesmade != 0 {
                        Controls_SetConfig(s_controls);
                    }
                    break 'ignorekey;
                }

                _ => break 'ignorekey,
            }
        } else {
            if key & K_CHAR_FLAG != 0 {
                break 'ignorekey;
            }

            match key as keyNum_t {
                K_ESCAPE => {
                    s.waitingforkey = qfalse;
                    Controls_Update(s_controls);
                    return ui.qm.menu_out_sound;
                }

                0x60 /* '`' */ => break 'ignorekey,
                _ => {}
            }
        }

        s.changesmade = qtrue;

        if key != -1 {
            // remove from any other bind
            let mut bindptr = (*s_controls).bindings.as_mut_ptr();
            loop {
                let b = &mut *bindptr;
                if b.label.is_null() {
                    break;
                }

                if b.bind2 == key {
                    b.bind2 = -1;
                }

                if b.bind1 == key {
                    b.bind1 = b.bind2;
                    b.bind2 = -1;
                }
                bindptr = bindptr.add(1);
            }
        }

        // assign key to local store
        let id = (*(*s.menu.items.as_ptr().offset(s.menu.cursor as isize) as *mut menucommon_s)).id;
        let mut bindptr = (*s_controls).bindings.as_mut_ptr();
        loop {
            let b = &mut *bindptr;
            if b.label.is_null() {
                break;
            }

            if b.id == id {
                found = qtrue;
                if key == -1 {
                    if b.bind1 != -1 {
                        trap_Key_SetBinding(b.bind1, c"");
                        b.bind1 = -1;
                    }
                    if b.bind2 != -1 {
                        trap_Key_SetBinding(b.bind2, c"");
                        b.bind2 = -1;
                    }
                } else if b.bind1 == -1 {
                    b.bind1 = key;
                } else if b.bind1 != key && b.bind2 == -1 {
                    b.bind2 = key;
                } else {
                    trap_Key_SetBinding(b.bind1, c"");
                    trap_Key_SetBinding(b.bind2, c"");
                    b.bind1 = key;
                    b.bind2 = -1;
                }
                break;
            }
            bindptr = bindptr.add(1);
        }

        s.waitingforkey = qfalse;

        if found != 0 {
            Controls_Update(s_controls);
            return ui.qm.menu_out_sound;
        }
    }

    // ignorekey:
    Menu_DefaultKey(ui, &mut s.menu, key)
}

/*
=================
Controls_ResetDefaults_Action
=================
*/
unsafe fn Controls_ResetDefaults_Action(ui: &mut Ui, result: qboolean) {
    let s_controls: *mut controls_t = ui.menu::<controls_t>();
    if result == 0 {
        return;
    }

    (*s_controls).changesmade = qtrue;
    Controls_SetDefaults(s_controls);
    Controls_Update(s_controls);
}

/*
=================
Controls_ResetDefaults_Draw
=================
*/
unsafe fn Controls_ResetDefaults_Draw(ui: &mut Ui) {
    UI_DrawProportionalString(
        ui,
        SCREEN_WIDTH / 2,
        356 + PROP_HEIGHT * 0,
        c!("WARNING: This will reset all"),
        UI_CENTER | UI_SMALLFONT,
        color_yellow.as_ptr().cast_mut(),
    );
    UI_DrawProportionalString(
        ui,
        SCREEN_WIDTH / 2,
        356 + PROP_HEIGHT * 1,
        c!("controls to their default values."),
        UI_CENTER | UI_SMALLFONT,
        color_yellow.as_ptr().cast_mut(),
    );
}

/*
=================
Controls_MenuEvent
=================
*/
unsafe fn Controls_MenuEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_controls: *mut controls_t = ui.menu::<controls_t>();
    let s = &mut *addr_of_mut!((*s_controls));

    match (*(ptr as *mut menucommon_s)).id {
        ID_MOVEMENT => {
            if event == QM_ACTIVATED {
                s.section = C_MOVEMENT;
                Controls_Update(s_controls);
            }
        }

        ID_LOOKING => {
            if event == QM_ACTIVATED {
                s.section = C_LOOKING;
                Controls_Update(s_controls);
            }
        }

        ID_WEAPONS => {
            if event == QM_ACTIVATED {
                s.section = C_WEAPONS;
                Controls_Update(s_controls);
            }
        }

        ID_MISC => {
            if event == QM_ACTIVATED {
                s.section = C_MISC;
                Controls_Update(s_controls);
            }
        }

        ID_DEFAULTS => {
            if event == QM_ACTIVATED {
                UI_ConfirmMenu(
                    ui,
                    c!("SET TO DEFAULTS?"),
                    Some(Controls_ResetDefaults_Draw),
                    Some(Controls_ResetDefaults_Action),
                );
            }
        }

        ID_BACK => {
            if event == QM_ACTIVATED {
                if s.changesmade != 0 {
                    Controls_SetConfig(s_controls);
                }
                UI_PopMenu(ui);
            }
        }

        ID_SAVEANDEXIT => {
            if event == QM_ACTIVATED {
                Controls_SetConfig(s_controls);
                UI_PopMenu(ui);
            }
        }

        ID_EXIT => {
            if event == QM_ACTIVATED {
                UI_PopMenu(ui);
            }
        }

        ID_FREELOOK | ID_MOUSESPEED | ID_INVERTMOUSE | ID_SMOOTHMOUSE | ID_ALWAYSRUN | ID_AUTOSWITCH | ID_JOYENABLE
        | ID_JOYTHRESHOLD => {
            if event == QM_ACTIVATED {
                s.changesmade = qtrue;
            }
        }
        _ => {}
    }
}

/*
=================
Controls_ActionEvent
=================
*/
unsafe fn Controls_ActionEvent(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let s_controls: *mut controls_t = ui.menu::<controls_t>();
    if event == QM_LOSTFOCUS {
        Controls_UpdateModel(ui, s_controls, ANIM_IDLE);
    } else if event == QM_GOTFOCUS {
        Controls_UpdateModel(
            ui,
            s_controls,
            (*(*s_controls).bindings.as_ptr().offset((*(ptr as *mut menucommon_s)).id as isize)).anim,
        );
    } else if event == QM_ACTIVATED && (*s_controls).waitingforkey == 0 {
        (*s_controls).waitingforkey = 1;
        Controls_Update(s_controls);
    }
}

/*
=================
Controls_InitModel
=================
*/
unsafe fn Controls_InitModel(ui: &mut Ui, s_controls: *mut controls_t) {
    (*s_controls).playerinfo = std::mem::zeroed();

    UI_PlayerInfo_SetModel(addr_of_mut!((*s_controls).playerinfo), UI_Cvar_VariableString(c!("model")));

    Controls_UpdateModel(ui, s_controls, ANIM_IDLE);
}

/*
=================
Controls_InitWeapons
=================
*/
unsafe fn Controls_InitWeapons() {
    let mut item = bg_itemlist.as_ptr().add(1);
    while !(*item).classname.is_null() {
        if (*item).giType == IT_WEAPON {
            trap_R_RegisterModel(cstr_ptr((*item).world_model[0]));
        }
        item = item.add(1);
    }
}

/// A key binding of one of the groups.
fn Controls_Action(a: &mut menuaction_s, flags: c_uint, id: c_int) {
    a.generic.type_ = MTYPE_ACTION;
    a.generic.flags = flags;
    a.generic.callback = Some(Controls_ActionEvent);
    a.generic.ownerdraw = Some(Controls_DrawKeyBinding);
    a.generic.id = id;
}

/// A setting of one of the groups (radio button or slider).
fn Controls_Setting(c: &mut menucommon_s, type_: c_int, name: *const c_char, id: c_int) {
    c.type_ = type_;
    c.flags = QMF_SMALLFONT;
    c.x = SCREEN_WIDTH / 2;
    c.name = name as *mut c_char;
    c.id = id;
    c.callback = Some(Controls_MenuEvent);
    c.statusbar = Some(Controls_StatusBar);
}

/// One of the LOOK / MOVE / SHOOT / MISC tabs.
fn Controls_Tab(t: &mut menutext_s, id: c_int, y: c_int, string: *const c_char) {
    t.generic.type_ = MTYPE_PTEXT;
    t.generic.flags = QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS;
    t.generic.id = id;
    t.generic.callback = Some(Controls_MenuEvent);
    t.generic.x = 152;
    t.generic.y = y;
    t.string = string as *mut c_char;
    t.style = UI_RIGHT;
    t.color = color_red.as_ptr().cast_mut();
}

/*
=================
Controls_MenuInit
=================
*/
unsafe fn Controls_MenuInit(ui: &mut Ui) -> Box<controls_t> {
    // zero set all our globals
    let mut s_controls_box: Box<controls_t> = Box::<controls_t>::new_zeroed().assume_init();
    let s_controls: *mut controls_t = &mut *s_controls_box;
    let s = &mut *addr_of_mut!((*s_controls));
    s.bindings = G_BINDINGS;
    s.configcvars = G_CONFIGCVARS;

    Controls_Cache();

    s.menu.key = Some(Controls_MenuKey);
    s.menu.wrapAround = qtrue;
    s.menu.fullscreen = qtrue;

    s.banner.generic.type_ = MTYPE_BTEXT;
    s.banner.generic.flags = QMF_CENTER_JUSTIFY;
    s.banner.generic.x = 320;
    s.banner.generic.y = 16;
    s.banner.string = c!("CONTROLS") as *mut c_char;
    s.banner.color = color_white.as_ptr().cast_mut();
    s.banner.style = UI_CENTER;

    s.framel.generic.type_ = MTYPE_BITMAP;
    s.framel.generic.name = ART_FRAMEL as *mut c_char;
    s.framel.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    s.framel.generic.x = 0;
    s.framel.generic.y = 78;
    s.framel.width = 256;
    s.framel.height = 329;

    s.framer.generic.type_ = MTYPE_BITMAP;
    s.framer.generic.name = ART_FRAMER as *mut c_char;
    s.framer.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    s.framer.generic.x = 376;
    s.framer.generic.y = 76;
    s.framer.width = 256;
    s.framer.height = 334;

    Controls_Tab(&mut s.looking, ID_LOOKING, 240 - 2 * PROP_HEIGHT, c!("LOOK"));
    Controls_Tab(&mut s.movement, ID_MOVEMENT, 240 - PROP_HEIGHT, c!("MOVE"));
    Controls_Tab(&mut s.weapons, ID_WEAPONS, 240, c!("SHOOT"));
    Controls_Tab(&mut s.misc, ID_MISC, 240 + PROP_HEIGHT, c!("MISC"));

    s.back.generic.type_ = MTYPE_BITMAP;
    s.back.generic.name = ART_BACK0 as *mut c_char;
    s.back.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    s.back.generic.x = 0;
    s.back.generic.y = 480 - 64;
    s.back.generic.id = ID_BACK;
    s.back.generic.callback = Some(Controls_MenuEvent);
    s.back.width = 128;
    s.back.height = 64;
    s.back.focuspic = ART_BACK1 as *mut c_char;

    s.player.generic.type_ = MTYPE_BITMAP;
    s.player.generic.flags = QMF_INACTIVE;
    s.player.generic.ownerdraw = Some(Controls_DrawPlayer);
    s.player.generic.x = 400;
    s.player.generic.y = -40;
    s.player.width = 32 * 10;
    s.player.height = 56 * 10;

    let f = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_GRAYED | QMF_HIDDEN;
    Controls_Action(&mut s.walkforward, f, ID_FORWARD);
    Controls_Action(&mut s.backpedal, f, ID_BACKPEDAL);
    Controls_Action(&mut s.stepleft, f, ID_MOVELEFT);
    Controls_Action(&mut s.stepright, f, ID_MOVERIGHT);
    Controls_Action(&mut s.moveup, f, ID_MOVEUP);
    Controls_Action(&mut s.movedown, f, ID_MOVEDOWN);
    Controls_Action(&mut s.turnleft, f, ID_LEFT);
    Controls_Action(&mut s.turnright, f, ID_RIGHT);
    Controls_Action(&mut s.sidestep, f, ID_STRAFE);
    Controls_Action(&mut s.run, f, ID_SPEED);
    Controls_Action(&mut s.chainsaw, f, ID_WEAPON1);
    Controls_Action(&mut s.machinegun, f, ID_WEAPON2);
    Controls_Action(&mut s.shotgun, f, ID_WEAPON3);
    Controls_Action(&mut s.grenadelauncher, f, ID_WEAPON4);
    Controls_Action(&mut s.rocketlauncher, f, ID_WEAPON5);
    Controls_Action(&mut s.lightning, f, ID_WEAPON6);
    Controls_Action(&mut s.railgun, f, ID_WEAPON7);
    Controls_Action(&mut s.plasma, f, ID_WEAPON8);
    Controls_Action(&mut s.bfg, f, ID_WEAPON9);
    Controls_Action(&mut s.attack, f, ID_ATTACK);
    Controls_Action(&mut s.prevweapon, f, ID_WEAPPREV);
    Controls_Action(&mut s.nextweapon, f, ID_WEAPNEXT);
    Controls_Action(&mut s.lookup, f, ID_LOOKUP);
    Controls_Action(&mut s.lookdown, f, ID_LOOKDOWN);
    Controls_Action(
        &mut s.mouselook,
        QMF_LEFT_JUSTIFY | QMF_HIGHLIGHT_IF_FOCUS | QMF_GRAYED | QMF_HIDDEN,
        ID_MOUSELOOK,
    );

    Controls_Setting(&mut s.freelook.generic, MTYPE_RADIOBUTTON, c!("free look"), ID_FREELOOK);

    Controls_Action(&mut s.centerview, f, ID_CENTERVIEW);
    Controls_Action(&mut s.zoomview, f, ID_ZOOMVIEW);
    Controls_Action(&mut s.useitem, f, ID_USEITEM);
    Controls_Action(&mut s.showscores, f, ID_SHOWSCORES);

    Controls_Setting(&mut s.invertmouse.generic, MTYPE_RADIOBUTTON, c!("invert mouse"), ID_INVERTMOUSE);
    Controls_Setting(&mut s.smoothmouse.generic, MTYPE_RADIOBUTTON, c!("smooth mouse"), ID_SMOOTHMOUSE);
    Controls_Setting(&mut s.alwaysrun.generic, MTYPE_RADIOBUTTON, c!("always run"), ID_ALWAYSRUN);
    Controls_Setting(&mut s.autoswitch.generic, MTYPE_RADIOBUTTON, c!("autoswitch weapons"), ID_AUTOSWITCH);

    Controls_Setting(&mut s.sensitivity.generic, MTYPE_SLIDER, c!("mouse speed"), ID_MOUSESPEED);
    s.sensitivity.minvalue = 2.0;
    s.sensitivity.maxvalue = 30.0;

    Controls_Action(&mut s.gesture, f, ID_GESTURE);
    Controls_Action(&mut s.chat, f, ID_CHAT);
    Controls_Action(&mut s.chat2, f, ID_CHAT2);
    Controls_Action(&mut s.chat3, f, ID_CHAT3);
    Controls_Action(&mut s.chat4, f, ID_CHAT4);

    Controls_Setting(&mut s.joyenable.generic, MTYPE_RADIOBUTTON, c!("joystick"), ID_JOYENABLE);

    Controls_Setting(&mut s.joythreshold.generic, MTYPE_SLIDER, c!("joystick threshold"), ID_JOYTHRESHOLD);
    s.joythreshold.minvalue = 0.05;
    s.joythreshold.maxvalue = 0.75;

    s.name.generic.type_ = MTYPE_PTEXT;
    s.name.generic.flags = QMF_CENTER_JUSTIFY | QMF_INACTIVE;
    s.name.generic.x = 320;
    s.name.generic.y = 440;
    s.name.string = s.playername.as_mut_ptr();
    s.name.style = UI_CENTER;
    s.name.color = text_color_normal.as_ptr().cast_mut();

    macro_rules! add {
        ($($f:ident),*) => {
            $( Menu_AddItem(&mut s.menu, addr_of_mut!(s.$f) as *mut c_void); )*
        };
    }
    add!(banner, framel, framer, player, name);

    add!(looking, movement, weapons, misc);

    add!(sensitivity, smoothmouse, invertmouse, lookup, lookdown, mouselook, freelook, centerview, zoomview);
    add!(joyenable, joythreshold);

    add!(alwaysrun, run, walkforward, backpedal, stepleft, stepright, moveup, movedown, turnleft, turnright, sidestep);

    add!(attack, nextweapon, prevweapon, autoswitch, chainsaw, machinegun, shotgun, grenadelauncher);
    add!(rocketlauncher, lightning, railgun, plasma, bfg);

    add!(showscores, useitem, gesture, chat, chat2, chat3, chat4);

    add!(back);

    trap_Cvar_VariableStringBuffer(c"name", cbuf(s.name.string, 16));
    Q_CleanStr(s.name.string);

    // initialize the configurable cvars
    Controls_InitCvars(s_controls);

    // initialize the current config
    Controls_GetConfig(s_controls);

    // intialize the model
    Controls_InitModel(ui, s_controls);

    // intialize the weapons
    Controls_InitWeapons();

    // initial default section
    s.section = C_LOOKING;

    // update the ui
    Controls_Update(s_controls);

    s_controls_box
}

/*
=================
Controls_Cache
=================
*/
pub unsafe fn Controls_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMEL));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_FRAMER));
}

/*
=================
UI_ControlsMenu
=================
*/
pub unsafe fn UI_ControlsMenu(ui: &mut Ui) {
    let s_controls_box = Controls_MenuInit(ui);
    UI_PushMenu(ui, Menu::from(s_controls_box));
}
