//! code/q3_ui/ui_local.h: the q3_ui types (menus, items, uiStatic_t, playerInfo_t) and constants. The functions and globals it declares are defined in the modules of the C files that define them.
//!
//! Generated from the C header with bindgen 0.73 (once, then kept here as
//! source), so the layouts are the C's. C enums are `c_int` with one
//! constant per enumerator.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use std::borrow::Cow;
use super::*;

/// ui_local.h redefines the API version to the old ui's
pub const UI_API_VERSION: i32 = 4;

pub const RCOLUMN_OFFSET: i32 = 16;
pub const LCOLUMN_OFFSET: i32 = -16;
pub const SLIDER_RANGE: i32 = 10;
pub const MAX_EDIT_LINE: i32 = 256;
pub const MAX_MENUDEPTH: i32 = 8;
pub const MAX_MENUITEMS: i32 = 64;
pub const MTYPE_NULL: i32 = 0;
pub const MTYPE_SLIDER: i32 = 1;
pub const MTYPE_ACTION: i32 = 2;
pub const MTYPE_SPINCONTROL: i32 = 3;
pub const MTYPE_FIELD: i32 = 4;
pub const MTYPE_RADIOBUTTON: i32 = 5;
pub const MTYPE_BITMAP: i32 = 6;
pub const MTYPE_TEXT: i32 = 7;
pub const MTYPE_SCROLLLIST: i32 = 8;
pub const MTYPE_PTEXT: i32 = 9;
pub const MTYPE_BTEXT: i32 = 10;
pub const QMF_BLINK: c_uint = 1;
pub const QMF_SMALLFONT: c_uint = 2;
pub const QMF_LEFT_JUSTIFY: c_uint = 4;
pub const QMF_CENTER_JUSTIFY: c_uint = 8;
pub const QMF_RIGHT_JUSTIFY: c_uint = 16;
pub const QMF_NUMBERSONLY: c_uint = 32;
pub const QMF_HIGHLIGHT: c_uint = 64;
pub const QMF_HIGHLIGHT_IF_FOCUS: c_uint = 128;
pub const QMF_PULSEIFFOCUS: c_uint = 256;
pub const QMF_HASMOUSEFOCUS: c_uint = 512;
pub const QMF_NOONOFFTEXT: c_uint = 1024;
pub const QMF_MOUSEONLY: c_uint = 2048;
pub const QMF_HIDDEN: c_uint = 4096;
pub const QMF_GRAYED: c_uint = 8192;
pub const QMF_INACTIVE: c_uint = 16384;
pub const QMF_NODEFAULTINIT: c_uint = 32768;
pub const QMF_OWNERDRAW: c_uint = 65536;
pub const QMF_PULSE: c_uint = 131072;
pub const QMF_LOWERCASE: c_uint = 262144;
pub const QMF_UPPERCASE: c_uint = 524288;
pub const QMF_SILENT: c_uint = 1048576;
pub const QM_GOTFOCUS: i32 = 1;
pub const QM_LOSTFOCUS: i32 = 2;
pub const QM_ACTIVATED: i32 = 3;
pub const MAX_FAVORITESERVERS: i32 = 16;
pub type voidfunc_f = Option<fn(&mut Ui)>;

/// An item of a menu: the C's `void *` into the menu's state (an entry of
/// menuframework_s.items, a callback's `self`), as the field of the
/// menu's state it names (`field`, numbered by [`menu_items!`]) and, for
/// an array of items, the element (`index`; 0 otherwise). A menu names its
/// own items by the associated constants menu_items! makes:
/// `confirmMenu_t::yes`, `addBotsMenuInfo_t::bots.at(n)`.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub struct ItemId {
    pub field: u16,
    pub index: u16,
}
q3zero::zeroable!(ItemId);

impl ItemId {
    pub const fn new(field: u16, index: u16) -> ItemId {
        ItemId { field, index }
    }
    /// element i of an array of items
    pub const fn at(self, i: usize) -> ItemId {
        ItemId { field: self.field, index: i as u16 }
    }
}

/// A string an item shows (the C's `char *` name and string fields): NULL,
/// a string literal, or a buffer of the menu's own state, which the
/// framework reads through the menu's [`MenuItems::buf`] when it draws
/// (so what the menu writes there later shows, as through the C's pointer).
/// The two numbers are the menu's own naming of its buffers.
#[derive(Copy, Clone, Debug, Default)]
#[repr(C, u8)]
pub enum ItemStr {
    #[default]
    None = 0,
    Static(&'static CStr),
    Buf(u16, u16),
}
q3zero::zeroable!(ItemStr);

/// A list's item names (menulist_s.itemnames, the C's `const char **`): a
/// constant table (its length is where the C's NULL was), or a table of
/// the menu's own state, whose i-th name the menu's [`MenuItems::name`]
/// gives (the number is the menu's own naming of its tables).
#[derive(Copy, Clone, Debug, Default)]
#[repr(C, u8)]
pub enum ItemNames {
    #[default]
    None = 0,
    Static(&'static [&'static CStr]),
    Buf(u16),
}
q3zero::zeroable!(ItemNames);

/// An item, by its type (the C cast the `void *` by generic.type_)
pub enum ItemMut<'a> {
    Action(&'a mut menuaction_s),
    Text(&'a mut menutext_s),
    Bitmap(&'a mut menubitmap_s),
    Slider(&'a mut menuslider_s),
    /// MTYPE_SPINCONTROL and MTYPE_SCROLLLIST
    List(&'a mut menulist_s),
    RadioButton(&'a mut menuradiobutton_s),
    Field(&'a mut menufield_s),
}

impl<'a> ItemMut<'a> {
    /// the item's menucommon_s (the C's cast of the item to it)
    pub fn common(self) -> &'a mut menucommon_s {
        match self {
            ItemMut::Action(i) => &mut i.generic,
            ItemMut::Text(i) => &mut i.generic,
            ItemMut::Bitmap(i) => &mut i.generic,
            ItemMut::Slider(i) => &mut i.generic,
            ItemMut::List(i) => &mut i.generic,
            ItemMut::RadioButton(i) => &mut i.generic,
            ItemMut::Field(i) => &mut i.generic,
        }
    }
}

/// `ItemMut::X(i) => i`, or a panic (the C's cast to the wrong type)
macro_rules! item_as {
    ($($f:ident: $v:ident($t:ty);)*) => {
        impl<'a> ItemMut<'a> {
            $(
                #[track_caller]
                pub fn $f(self) -> &'a mut $t {
                    match self {
                        ItemMut::$v(i) => i,
                        _ => panic!(concat!("menu item is not a ", stringify!($t))),
                    }
                }
            )*
        }
    };
}
item_as! {
    action: Action(menuaction_s);
    text: Text(menutext_s);
    bitmap: Bitmap(menubitmap_s);
    slider: Slider(menuslider_s);
    list: List(menulist_s);
    radiobutton: RadioButton(menuradiobutton_s);
    field: Field(menufield_s);
}

/// A menu's state as the framework (ui_qmenu.rs) sees it: its
/// menuframework_s and its items by [`ItemId`]. Implemented by
/// [`menu_items!`]. Callbacks get the state as `&mut dyn MenuItems` and
/// take their own type back with [`state`](dyn MenuItems::state).
pub trait MenuItems: std::any::Any {
    fn frame(&mut self) -> &mut menuframework_s;
    fn item(&mut self, id: ItemId) -> ItemMut<'_>;
    /// the string of [`ItemStr::Buf`]`(a, b)`
    fn buf(&self, a: u16, b: u16) -> CString {
        let _ = (a, b);
        unreachable!("menu has no string buffers")
    }
    /// name `i` of [`ItemNames::Buf`]`(a)`
    fn name(&self, a: u16, i: usize) -> CString {
        let _ = (a, i);
        unreachable!("menu has no name tables")
    }
    fn as_any(&mut self) -> &mut dyn std::any::Any;
}

impl dyn MenuItems {
    /// The menu's own state (a callback's: the C's file static)
    #[track_caller]
    pub fn state<T: MenuItems>(&mut self) -> &mut T {
        match self.as_any().downcast_mut::<T>() {
            Some(s) => s,
            None => panic!("UI: not a {} menu", std::any::type_name::<T>()),
        }
    }
    /// the item's menucommon_s
    pub fn common(&mut self, id: ItemId) -> &mut menucommon_s {
        self.item(id).common()
    }
    /// the text of an ItemStr (None: the C's NULL)
    pub fn str(&self, s: ItemStr) -> Option<Cow<'_, CStr>> {
        match s {
            ItemStr::None => None,
            ItemStr::Static(s) => Some(Cow::Borrowed(s)),
            ItemStr::Buf(a, b) => Some(Cow::Owned(self.buf(a, b))),
        }
    }
    /// name `i` of a list's names
    pub fn item_name(&self, names: ItemNames, i: usize) -> Cow<'_, CStr> {
        match names {
            ItemNames::None => panic!("UI: list without names"),
            ItemNames::Static(t) => Cow::Borrowed(t[i]),
            ItemNames::Buf(a) => Cow::Owned(self.name(a, i)),
        }
    }
}

/// `menu_items! { state_t { field: Kind, array: [Kind], ... } extra fns }`:
/// `impl MenuItems for state_t` (its framework is the field `menu`), and
/// an `ItemId` constant per item field, with the field's name
/// (`state_t::field`; an array's is its element 0, `.at(i)` the others).
/// Kind is the ItemMut variant (Action, Text, Bitmap, Slider, List,
/// RadioButton, Field). The extra fns (buf, name) go into the impl.
#[macro_export]
macro_rules! menu_items {
    ($t:ty { $($f:ident: $k:tt),* $(,)? } $($extra:item)*) => {
        impl $t {
            $crate::menu_items!(@ids 0u16; $($f)*);
        }
        impl $crate::ui_local_h::MenuItems for $t {
            fn frame(&mut self) -> &mut $crate::ui_local_h::menuframework_s {
                &mut self.menu
            }
            #[allow(unreachable_code, unused_variables)]
            fn item(&mut self, id: $crate::ui_local_h::ItemId) -> $crate::ui_local_h::ItemMut<'_> {
                let s = self;
                $(
                    if id.field == <$t>::$f.field {
                        return $crate::menu_items!(@acc s $f $k id);
                    }
                )*
                panic!("UI: no item {:?} in {}", id, stringify!($t))
            }
            fn as_any(&mut self) -> &mut dyn ::std::any::Any {
                self
            }
            $($extra)*
        }
    };
    (@ids $n:expr;) => {};
    (@ids $n:expr; $f:ident $($rest:ident)*) => {
        #[allow(non_upper_case_globals)]
        pub const $f: $crate::ui_local_h::ItemId = $crate::ui_local_h::ItemId::new($n, 0);
        $crate::menu_items!(@ids $n + 1; $($rest)*);
    };
    (@acc $s:ident $f:ident [$k:ident] $id:ident) => {
        $crate::ui_local_h::ItemMut::$k(&mut $s.$f[$id.index as usize])
    };
    (@acc $s:ident $f:ident $k:ident $id:ident) => {
        $crate::ui_local_h::ItemMut::$k(&mut $s.$f)
    };
}

#[derive(Copy, Clone)]
pub struct menuframework_s {
    pub cursor: c_int,
    pub cursor_prev: c_int,
    pub nitems: c_int,
    pub items: [ItemId; 64usize],
    pub draw: Option<fn(&mut Ui, &mut dyn MenuItems)>,
    pub key: Option<fn(&mut Ui, &mut dyn MenuItems, key: c_int) -> sfxHandle_t>,
    pub wrapAround: qboolean,
    pub fullscreen: qboolean,
    pub showlogo: qboolean,
}
q3zero::zeroable!(menuframework_s);
/// An item's event callback: the menu, the item (the C's `self`), the event
pub type ItemCallback = fn(&mut Ui, &mut dyn MenuItems, ItemId, c_int);
/// An item's statusbar or ownerdraw function: the menu, the item
pub type ItemDraw = fn(&mut Ui, &mut dyn MenuItems, ItemId);
/// The C's `parent` is the menu the framework gets with the item.
#[derive(Copy, Clone)]
pub struct menucommon_s {
    pub type_: c_int,
    pub name: ItemStr,
    pub id: c_int,
    pub x: c_int,
    pub y: c_int,
    pub left: c_int,
    pub top: c_int,
    pub right: c_int,
    pub bottom: c_int,
    pub menuPosition: c_int,
    pub flags: c_uint,
    pub callback: Option<ItemCallback>,
    pub statusbar: Option<ItemDraw>,
    pub ownerdraw: Option<ItemDraw>,
}
q3zero::zeroable!(menucommon_s);
#[derive(Copy, Clone)]
pub struct mfield_t {
    pub cursor: c_int,
    pub scroll: c_int,
    pub widthInChars: c_int,
    pub buffer: [c_char; 256usize],
    pub maxchars: c_int,
}
q3zero::zeroable!(mfield_t);
#[derive(Copy, Clone)]
pub struct menufield_s {
    pub generic: menucommon_s,
    pub field: mfield_t,
}
q3zero::zeroable!(menufield_s);
#[derive(Copy, Clone)]
pub struct menuslider_s {
    pub generic: menucommon_s,
    pub minvalue: f32,
    pub maxvalue: f32,
    pub curvalue: f32,
    pub range: f32,
}
q3zero::zeroable!(menuslider_s);
#[derive(Copy, Clone)]
pub struct menulist_s {
    pub generic: menucommon_s,
    pub oldvalue: c_int,
    pub curvalue: c_int,
    pub numitems: c_int,
    pub top: c_int,
    pub itemnames: ItemNames,
    pub width: c_int,
    pub height: c_int,
    pub columns: c_int,
    pub seperation: c_int,
}
q3zero::zeroable!(menulist_s);
#[derive(Copy, Clone)]
pub struct menuaction_s {
    pub generic: menucommon_s,
}
q3zero::zeroable!(menuaction_s);
#[derive(Copy, Clone)]
pub struct menuradiobutton_s {
    pub generic: menucommon_s,
    pub curvalue: c_int,
}
q3zero::zeroable!(menuradiobutton_s);
/// The bitmap's name is generic.name
#[derive(Copy, Clone)]
pub struct menubitmap_s {
    pub generic: menucommon_s,
    pub focuspic: Option<&'static CStr>,
    pub errorpic: Option<&'static CStr>,
    pub shader: qhandle_t,
    pub focusshader: qhandle_t,
    pub width: c_int,
    pub height: c_int,
    pub focuscolor: Option<&'static vec4_t>,
}
q3zero::zeroable!(menubitmap_s);
#[derive(Copy, Clone)]
pub struct menutext_s {
    pub generic: menucommon_s,
    pub string: ItemStr,
    pub style: c_int,
    pub color: Option<&'static vec4_t>,
}
q3zero::zeroable!(menutext_s);
///FIXME ripped from cg_local.h
#[derive(Copy, Clone)]
pub struct lerpFrame_t {
    pub oldFrame: c_int,
    /// time when ->oldFrame was exactly on
    pub oldFrameTime: c_int,
    pub frame: c_int,
    /// time when ->frame will be exactly on
    pub frameTime: c_int,
    pub backlerp: f32,
    pub yawAngle: f32,
    pub yawing: qboolean,
    pub pitchAngle: f32,
    pub pitching: qboolean,
    /// may include ANIM_TOGGLEBIT
    pub animationNumber: c_int,
    /// in the playerInfo_t's animations
    pub animation: Idx,
    /// time when the first frame of the animation will be exact
    pub animationTime: c_int,
}
q3zero::zeroable!(lerpFrame_t);
#[derive(Copy, Clone)]
pub struct playerInfo_t {
    /// model info
    pub legsModel: qhandle_t,
    pub legsSkin: qhandle_t,
    pub legs: lerpFrame_t,
    pub torsoModel: qhandle_t,
    pub torsoSkin: qhandle_t,
    pub torso: lerpFrame_t,
    pub headModel: qhandle_t,
    pub headSkin: qhandle_t,
    pub animations: [animation_t; 31usize],
    pub weaponModel: qhandle_t,
    pub barrelModel: qhandle_t,
    pub flashModel: qhandle_t,
    pub flashDlightColor: vec3_t,
    pub muzzleFlashTime: c_int,
    /// currently in use drawing parms
    pub viewAngles: vec3_t,
    pub moveAngles: vec3_t,
    pub currentWeapon: weapon_t,
    pub legsAnim: c_int,
    pub torsoAnim: c_int,
    /// animation vars
    pub weapon: weapon_t,
    pub lastWeapon: weapon_t,
    pub pendingWeapon: weapon_t,
    pub weaponTimer: c_int,
    pub pendingLegsAnim: c_int,
    pub torsoAnimationTimer: c_int,
    pub pendingTorsoAnim: c_int,
    pub legsAnimationTimer: c_int,
    pub chat: qboolean,
    pub newModel: qboolean,
    pub barrelSpinning: qboolean,
    pub barrelAngle: f32,
    pub barrelTime: c_int,
    pub realWeapon: c_int,
}
q3zero::zeroable!(playerInfo_t);
///
/// ui_atoms.c
///
#[derive(Copy, Clone)]
pub struct uiStatic_t {
    pub frametime: c_int,
    pub realtime: c_int,
    pub cursorx: c_int,
    pub cursory: c_int,
    pub glconfig: glconfig_t,
    pub debug: qboolean,
    pub whiteShader: qhandle_t,
    pub menuBackShader: qhandle_t,
    pub menuBackNoLogoShader: qhandle_t,
    pub charset: qhandle_t,
    pub charsetProp: qhandle_t,
    pub charsetPropGlow: qhandle_t,
    pub charsetPropB: qhandle_t,
    pub cursor: qhandle_t,
    pub rb_on: qhandle_t,
    pub rb_off: qhandle_t,
    pub scale: f32,
    pub bias: f32,
    pub demoversion: qboolean,
    pub firstdraw: qboolean,
}
q3zero::zeroable!(uiStatic_t);
pub const AWARD_ACCURACY: awardType_t = 0;
pub const AWARD_IMPRESSIVE: awardType_t = 1;
pub const AWARD_EXCELLENT: awardType_t = 2;
pub const AWARD_GAUNTLET: awardType_t = 3;
pub const AWARD_FRAGS: awardType_t = 4;
pub const AWARD_PERFECT: awardType_t = 5;
///
/// ui_gameinfo.c
///
pub type awardType_t = c_int;
// ui_local.h also declares functions and globals that no q3_ui file defines
// (ui_cdkey, Menu_Focus, the menu_*_color vectors, and the menus of
// ui_specifyleague.c, ui_rankings.c, ui_login.c, ui_signup.c and
// ui_rankstatus.c, which are not part of q3_ui). Nothing uses them, so they
// are left out.
