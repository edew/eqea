//! code/ui/keycodes.h (the same as code/q3_ui/keycodes.h): the key numbers
//! (keyNum_t). One copy for the four module builds (q3cgame, q3cgame-mp,
//! q3ui, q3ui-mp), which include it by `#[path]`.
//!
//! Generated from the C header with bindgen 0.73 (once, then kept here as
//! source). C enums are `c_int` constants.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

pub const K_CHAR_FLAG: i32 = 1024;
pub const K_TAB: keyNum_t = 9;
pub const K_ENTER: keyNum_t = 13;
pub const K_ESCAPE: keyNum_t = 27;
pub const K_SPACE: keyNum_t = 32;
pub const K_BACKSPACE: keyNum_t = 127;
pub const K_COMMAND: keyNum_t = 128;
pub const K_CAPSLOCK: keyNum_t = 129;
pub const K_POWER: keyNum_t = 130;
pub const K_PAUSE: keyNum_t = 131;
pub const K_UPARROW: keyNum_t = 132;
pub const K_DOWNARROW: keyNum_t = 133;
pub const K_LEFTARROW: keyNum_t = 134;
pub const K_RIGHTARROW: keyNum_t = 135;
pub const K_ALT: keyNum_t = 136;
pub const K_CTRL: keyNum_t = 137;
pub const K_SHIFT: keyNum_t = 138;
pub const K_INS: keyNum_t = 139;
pub const K_DEL: keyNum_t = 140;
pub const K_PGDN: keyNum_t = 141;
pub const K_PGUP: keyNum_t = 142;
pub const K_HOME: keyNum_t = 143;
pub const K_END: keyNum_t = 144;
pub const K_F1: keyNum_t = 145;
pub const K_F2: keyNum_t = 146;
pub const K_F3: keyNum_t = 147;
pub const K_F4: keyNum_t = 148;
pub const K_F5: keyNum_t = 149;
pub const K_F6: keyNum_t = 150;
pub const K_F7: keyNum_t = 151;
pub const K_F8: keyNum_t = 152;
pub const K_F9: keyNum_t = 153;
pub const K_F10: keyNum_t = 154;
pub const K_F11: keyNum_t = 155;
pub const K_F12: keyNum_t = 156;
pub const K_F13: keyNum_t = 157;
pub const K_F14: keyNum_t = 158;
pub const K_F15: keyNum_t = 159;
pub const K_KP_HOME: keyNum_t = 160;
pub const K_KP_UPARROW: keyNum_t = 161;
pub const K_KP_PGUP: keyNum_t = 162;
pub const K_KP_LEFTARROW: keyNum_t = 163;
pub const K_KP_5: keyNum_t = 164;
pub const K_KP_RIGHTARROW: keyNum_t = 165;
pub const K_KP_END: keyNum_t = 166;
pub const K_KP_DOWNARROW: keyNum_t = 167;
pub const K_KP_PGDN: keyNum_t = 168;
pub const K_KP_ENTER: keyNum_t = 169;
pub const K_KP_INS: keyNum_t = 170;
pub const K_KP_DEL: keyNum_t = 171;
pub const K_KP_SLASH: keyNum_t = 172;
pub const K_KP_MINUS: keyNum_t = 173;
pub const K_KP_PLUS: keyNum_t = 174;
pub const K_KP_NUMLOCK: keyNum_t = 175;
pub const K_KP_STAR: keyNum_t = 176;
pub const K_KP_EQUALS: keyNum_t = 177;
pub const K_MOUSE1: keyNum_t = 178;
pub const K_MOUSE2: keyNum_t = 179;
pub const K_MOUSE3: keyNum_t = 180;
pub const K_MOUSE4: keyNum_t = 181;
pub const K_MOUSE5: keyNum_t = 182;
pub const K_MWHEELDOWN: keyNum_t = 183;
pub const K_MWHEELUP: keyNum_t = 184;
pub const K_JOY1: keyNum_t = 185;
pub const K_JOY2: keyNum_t = 186;
pub const K_JOY3: keyNum_t = 187;
pub const K_JOY4: keyNum_t = 188;
pub const K_JOY5: keyNum_t = 189;
pub const K_JOY6: keyNum_t = 190;
pub const K_JOY7: keyNum_t = 191;
pub const K_JOY8: keyNum_t = 192;
pub const K_JOY9: keyNum_t = 193;
pub const K_JOY10: keyNum_t = 194;
pub const K_JOY11: keyNum_t = 195;
pub const K_JOY12: keyNum_t = 196;
pub const K_JOY13: keyNum_t = 197;
pub const K_JOY14: keyNum_t = 198;
pub const K_JOY15: keyNum_t = 199;
pub const K_JOY16: keyNum_t = 200;
pub const K_JOY17: keyNum_t = 201;
pub const K_JOY18: keyNum_t = 202;
pub const K_JOY19: keyNum_t = 203;
pub const K_JOY20: keyNum_t = 204;
pub const K_JOY21: keyNum_t = 205;
pub const K_JOY22: keyNum_t = 206;
pub const K_JOY23: keyNum_t = 207;
pub const K_JOY24: keyNum_t = 208;
pub const K_JOY25: keyNum_t = 209;
pub const K_JOY26: keyNum_t = 210;
pub const K_JOY27: keyNum_t = 211;
pub const K_JOY28: keyNum_t = 212;
pub const K_JOY29: keyNum_t = 213;
pub const K_JOY30: keyNum_t = 214;
pub const K_JOY31: keyNum_t = 215;
pub const K_JOY32: keyNum_t = 216;
pub const K_AUX1: keyNum_t = 217;
pub const K_AUX2: keyNum_t = 218;
pub const K_AUX3: keyNum_t = 219;
pub const K_AUX4: keyNum_t = 220;
pub const K_AUX5: keyNum_t = 221;
pub const K_AUX6: keyNum_t = 222;
pub const K_AUX7: keyNum_t = 223;
pub const K_AUX8: keyNum_t = 224;
pub const K_AUX9: keyNum_t = 225;
pub const K_AUX10: keyNum_t = 226;
pub const K_AUX11: keyNum_t = 227;
pub const K_AUX12: keyNum_t = 228;
pub const K_AUX13: keyNum_t = 229;
pub const K_AUX14: keyNum_t = 230;
pub const K_AUX15: keyNum_t = 231;
pub const K_AUX16: keyNum_t = 232;
/// this had better be <256!
pub const K_LAST_KEY: keyNum_t = 233;
/// normal keys should be passed as lowercased ascii
pub type keyNum_t = c_int;
