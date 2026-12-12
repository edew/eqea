// ui_shared.c lines 4308-5785 (to the end of the file): the keyword hash,
// the item keyword parsers (ItemParse_*, itemParseKeywords), Item_Parse,
// Item_InitControls, the menu keyword parsers (MenuParse_*,
// menuParseKeywords), Menu_Parse, Menu_New, Menu_PaintAll, the Display_*
// entry points and the cinematic/sound precache (Display_CacheAll), and
// Menu_OverActiveItem.
//
// Found in the C (this part):
// - The ItemParse_* functions cast item->typeData to whichever type data
//   the keyword expects, whatever type the item has: Item_ValidateTypeData
//   gives a text item only an editFieldDef_t (28 bytes, 32 in the pool),
//   and "columns", "doubleclick", "cvarStrList" and "cvarFloatList" then
//   write a listBoxDef_t / multiDef_t field past that allocation, into the
//   next allocations of memoryPool (a later item). Here typeData is a
//   TypeData enum: a write to type data of another kind is dropped (the
//   parser goes on as if it had written), the later items untouched.
// - MenuParse_itemDef: UI_Alloc returns NULL when the pool is full, and the
//   C then clears a NULL itemDef_t in Item_Init. Here it returns qfalse
//   (the menu parse fails with "couldn't parse menu keyword itemDef").
// - The model_* keywords (and asset_model, elementwidth, elementheight)
//   write through typeData without the NULL check the other keywords
//   make: an item of a type with no type data (a button, say) is a NULL
//   write in the C. Here they return qfalse when typeData is NULL, as the
//   C's own checked keywords (elementtype, columns, ...) do.

/*
===============
Keyword Hash
===============
*/

/// An item keyword's parser: an ItemParse_* function.
type ItemKeywordFn = fn(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean;
/// A menu keyword's parser: a MenuParse_* function (the C passes the
/// menuDef_t as an itemDef_t *).
type MenuKeywordFn = fn(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean;

/// The parser of a keyword, by Q_stricmp as the C's KeywordHash_Find
/// compares (the C finds it through a hash of the lower-cased keyword;
/// the tables have no two keywords equal but for case, so the first match
/// is the only one).
fn keyword_find<F: Copy>(table: &[(&CStr, F)], keyword: &CStr) -> Option<F> {
    table.iter().find(|k| Q_stricmp(k.0, keyword) == 0).map(|k| k.1)
}

/// A token's string
fn token_str(token: &pc_token_t) -> CString {
    q3core::cstr_raw::cstr(&token.string)
}

fn b2q(b: bool) -> qboolean {
    if b {
        qtrue
    } else {
        qfalse
    }
}

/// A copy of a pool string (the C's `const char *` into the pool, which a
/// callback must not be handed while it can re-enter); a NULL one (the
/// string pool was full) reads as "".
fn pool_string(dc: &mut dyn UiHost, p: Option<PStr>) -> CString {
    match p {
        Some(p) => dc.sh().str(p).to_owned(),
        None => CString::default(),
    }
}

/// Parses a value with `$parse` (PC_Int_Parse, ...) into a field of an item
/// (`$acc` item_mut, `$r` the ItemRef) or of a menu (menu_mut, MenuRef);
/// true if it parsed. The field is written back as the parser left it.
macro_rules! parse_into {
    ($dc:expr, $acc:ident, $r:expr, $parse:ident, $handle:expr, $($field:tt)+) => {{
        let mut v = $dc.sh().$acc($r).$($field)+;
        let ok = $parse($dc, $handle, &mut v);
        $dc.sh().$acc($r).$($field)+ = v;
        ok != 0
    }};
}

fn parse_float(dc: &mut dyn UiHost, handle: c_int) -> Option<f32> {
    let mut f: f32 = 0.0;
    if PC_Float_Parse(dc, handle, &mut f) != 0 {
        Some(f)
    } else {
        None
    }
}

fn parse_int(dc: &mut dyn UiHost, handle: c_int) -> Option<c_int> {
    let mut i: c_int = 0;
    if PC_Int_Parse(dc, handle, &mut i) != 0 {
        Some(i)
    } else {
        None
    }
}

/// PC_String_Parse's string (NULL when the string pool was full)
fn parse_string(dc: &mut dyn UiHost, handle: c_int) -> Option<Option<PStr>> {
    let mut s: Option<PStr> = None;
    if PC_String_Parse(dc, handle, &mut s) != 0 {
        Some(s)
    } else {
        None
    }
}

/// PC_Script_Parse's string
fn parse_script(dc: &mut dyn UiHost, handle: c_int) -> Option<Option<PStr>> {
    let mut s: Option<PStr> = None;
    if PC_Script_Parse(dc, handle, &mut s) != 0 {
        Some(s)
    } else {
        None
    }
}

/// the item's typeData is NULL
fn no_type_data(dc: &mut dyn UiHost, item: ItemRef) -> bool {
    matches!(dc.sh().item(item).typeData, TypeData::None)
}

// The item's type data as the struct a parser expects: None when it is of
// another kind (the write is then dropped, see the top of this part).
fn list_data(sh: &mut UiShared, item: ItemRef) -> Option<&mut listBoxDef_t> {
    match &mut sh.item_mut(item).typeData {
        TypeData::ListBox(l) => Some(l),
        _ => None,
    }
}

fn edit_data(sh: &mut UiShared, item: ItemRef) -> Option<&mut editFieldDef_t> {
    match &mut sh.item_mut(item).typeData {
        TypeData::EditField(e) => Some(e),
        _ => None,
    }
}

fn multi_data(sh: &mut UiShared, item: ItemRef) -> Option<&mut multiDef_t> {
    match &mut sh.item_mut(item).typeData {
        TypeData::Multi(m) => Some(m),
        _ => None,
    }
}

fn model_data(sh: &mut UiShared, item: ItemRef) -> Option<&mut modelDef_t> {
    match &mut sh.item_mut(item).typeData {
        TypeData::Model(m) => Some(m),
        _ => None,
    }
}

/*
===============
Item Keyword Parse functions
===============
*/

// name <string>
pub fn ItemParse_name(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_String_Parse, handle, window.name))
}

// name <string>
pub fn ItemParse_focusSound(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let Some(temp) = parse_string(dc, handle) else {
        return qfalse;
    };
    let name = pool_string(dc, temp);
    let sound = dc.registerSound(&name, qfalse);
    dc.sh().item_mut(item).focusSound = sound;
    qtrue
}

// text <string>
pub fn ItemParse_text(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_String_Parse, handle, text))
}

// group <string>
pub fn ItemParse_group(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_String_Parse, handle, window.group))
}

// asset_model <string>
pub fn ItemParse_asset_model(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    // Found in the C: no NULL check before the write through modelPtr.
    if no_type_data(dc, item) {
        return qfalse;
    }

    let Some(temp) = parse_string(dc, handle) else {
        return qfalse;
    };
    let name = pool_string(dc, temp);
    let asset = dc.registerModel(&name);
    dc.sh().item_mut(item).asset = asset;
    if let Some(m) = model_data(dc.sh(), item) {
        m.angle = crate::rand() % 360;
    }
    qtrue
}

// asset_shader <string>
pub fn ItemParse_asset_shader(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let Some(temp) = parse_string(dc, handle) else {
        return qfalse;
    };
    let name = pool_string(dc, temp);
    let asset = dc.registerShaderNoMip(&name);
    dc.sh().item_mut(item).asset = asset;
    qtrue
}

// model_origin <number> <number> <number>
pub fn ItemParse_model_origin(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    // Found in the C: no NULL check before the writes through modelPtr.
    if no_type_data(dc, item) {
        return qfalse;
    }

    let mut k = 0;
    while k < 3 {
        let Some(f) = parse_float(dc, handle) else {
            return qfalse;
        };
        if let Some(m) = model_data(dc.sh(), item) {
            m.origin[k] = f;
        }
        k += 1;
    }
    qtrue
}

// model_fovx <number>
pub fn ItemParse_model_fovx(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    // Found in the C: no NULL check before the write through modelPtr.
    if no_type_data(dc, item) {
        return qfalse;
    }

    let Some(f) = parse_float(dc, handle) else {
        return qfalse;
    };
    if let Some(m) = model_data(dc.sh(), item) {
        m.fov_x = f;
    }
    qtrue
}

// model_fovy <number>
pub fn ItemParse_model_fovy(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    // Found in the C: no NULL check before the write through modelPtr.
    if no_type_data(dc, item) {
        return qfalse;
    }

    let Some(f) = parse_float(dc, handle) else {
        return qfalse;
    };
    if let Some(m) = model_data(dc.sh(), item) {
        m.fov_y = f;
    }
    qtrue
}

// model_rotation <integer>
pub fn ItemParse_model_rotation(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    // Found in the C: no NULL check before the write through modelPtr.
    if no_type_data(dc, item) {
        return qfalse;
    }

    let Some(i) = parse_int(dc, handle) else {
        return qfalse;
    };
    if let Some(m) = model_data(dc.sh(), item) {
        m.rotationSpeed = i;
    }
    qtrue
}

// model_angle <integer>
pub fn ItemParse_model_angle(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    // Found in the C: no NULL check before the write through modelPtr.
    if no_type_data(dc, item) {
        return qfalse;
    }

    let Some(i) = parse_int(dc, handle) else {
        return qfalse;
    };
    if let Some(m) = model_data(dc.sh(), item) {
        m.angle = i;
    }
    qtrue
}

// rect <rectangle>
pub fn ItemParse_rect(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Rect_Parse, handle, window.rectClient))
}

// style <integer>
pub fn ItemParse_style(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Int_Parse, handle, window.style))
}

// decoration
pub fn ItemParse_decoration(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let _ = handle;
    dc.sh().item_mut(item).window.flags |= WINDOW_DECORATION;
    qtrue
}

// notselectable
pub fn ItemParse_notselectable(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let _ = handle;
    Item_ValidateTypeData(dc, item);
    if dc.sh().item(item).type_ == ITEM_TYPE_LISTBOX {
        if let Some(l) = list_data(dc.sh(), item) {
            l.notselectable = qtrue;
        }
    }
    qtrue
}

// manually wrapped
pub fn ItemParse_wrapped(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let _ = handle;
    dc.sh().item_mut(item).window.flags |= WINDOW_WRAPPED;
    qtrue
}

// auto wrapped
pub fn ItemParse_autowrapped(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let _ = handle;
    dc.sh().item_mut(item).window.flags |= WINDOW_AUTOWRAPPED;
    qtrue
}

// horizontalscroll
pub fn ItemParse_horizontalscroll(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let _ = handle;
    dc.sh().item_mut(item).window.flags |= WINDOW_HORIZONTAL;
    qtrue
}

// type <integer>
pub fn ItemParse_type(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    if !parse_into!(dc, item_mut, item, PC_Int_Parse, handle, type_) {
        return qfalse;
    }
    Item_ValidateTypeData(dc, item);
    qtrue
}

// elementwidth, used for listbox image elements
// uses textalignx for storage
pub fn ItemParse_elementwidth(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    // Found in the C: no NULL check before the write through listPtr.
    if no_type_data(dc, item) {
        return qfalse;
    }
    let Some(f) = parse_float(dc, handle) else {
        return qfalse;
    };
    if let Some(l) = list_data(dc.sh(), item) {
        l.elementWidth = f;
    }
    qtrue
}

// elementheight, used for listbox image elements
// uses textaligny for storage
pub fn ItemParse_elementheight(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    // Found in the C: no NULL check before the write through listPtr.
    if no_type_data(dc, item) {
        return qfalse;
    }
    let Some(f) = parse_float(dc, handle) else {
        return qfalse;
    };
    if let Some(l) = list_data(dc.sh(), item) {
        l.elementHeight = f;
    }
    qtrue
}

// feeder <float>
pub fn ItemParse_feeder(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Float_Parse, handle, special))
}

// elementtype, used to specify what type of elements a listbox contains
// uses textstyle for storage
pub fn ItemParse_elementtype(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    if no_type_data(dc, item) {
        return qfalse;
    }
    let Some(i) = parse_int(dc, handle) else {
        return qfalse;
    };
    if let Some(l) = list_data(dc.sh(), item) {
        l.elementStyle = i;
    }
    qtrue
}

// columns sets a number of columns and an x pos and width per..
pub fn ItemParse_columns(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    if no_type_data(dc, item) {
        return qfalse;
    }
    let Some(mut num) = parse_int(dc, handle) else {
        return qfalse;
    };
    if num > MAX_LB_COLUMNS {
        num = MAX_LB_COLUMNS;
    }
    // Found in the C: on a non-listbox item this writes past the item's
    // type data (see the top of this part).
    if let Some(l) = list_data(dc.sh(), item) {
        l.numColumns = num;
    }
    let mut i: c_int = 0;
    while i < num {
        let Some(pos) = parse_int(dc, handle) else {
            return qfalse;
        };
        let Some(width) = parse_int(dc, handle) else {
            return qfalse;
        };
        let Some(maxChars) = parse_int(dc, handle) else {
            return qfalse;
        };
        if let Some(l) = list_data(dc.sh(), item) {
            let col = &mut l.columnInfo[i as usize];
            col.pos = pos;
            col.width = width;
            col.maxChars = maxChars;
        }
        i += 1;
    }
    qtrue
}

pub fn ItemParse_border(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Int_Parse, handle, window.border))
}

pub fn ItemParse_bordersize(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Float_Parse, handle, window.borderSize))
}

pub fn ItemParse_visible(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let Some(i) = parse_int(dc, handle) else {
        return qfalse;
    };
    if i != 0 {
        dc.sh().item_mut(item).window.flags |= WINDOW_VISIBLE;
    }
    qtrue
}

pub fn ItemParse_ownerdraw(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    if !parse_into!(dc, item_mut, item, PC_Int_Parse, handle, window.ownerDraw) {
        return qfalse;
    }
    dc.sh().item_mut(item).type_ = ITEM_TYPE_OWNERDRAW;
    qtrue
}

pub fn ItemParse_align(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Int_Parse, handle, alignment))
}

pub fn ItemParse_textalign(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Int_Parse, handle, textalignment))
}

pub fn ItemParse_textalignx(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Float_Parse, handle, textalignx))
}

pub fn ItemParse_textaligny(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Float_Parse, handle, textaligny))
}

pub fn ItemParse_textscale(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Float_Parse, handle, textscale))
}

pub fn ItemParse_textstyle(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Int_Parse, handle, textStyle))
}

pub fn ItemParse_backcolor(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let mut i: usize = 0;
    while i < 4 {
        let Some(f) = parse_float(dc, handle) else {
            return qfalse;
        };
        dc.sh().item_mut(item).window.backColor[i] = f;
        i += 1;
    }
    qtrue
}

pub fn ItemParse_forecolor(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let mut i: usize = 0;
    while i < 4 {
        let Some(f) = parse_float(dc, handle) else {
            return qfalse;
        };
        let it = dc.sh().item_mut(item);
        it.window.foreColor[i] = f;
        it.window.flags |= WINDOW_FORECOLORSET;
        i += 1;
    }
    qtrue
}

pub fn ItemParse_bordercolor(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let mut i: usize = 0;
    while i < 4 {
        let Some(f) = parse_float(dc, handle) else {
            return qfalse;
        };
        dc.sh().item_mut(item).window.borderColor[i] = f;
        i += 1;
    }
    qtrue
}

pub fn ItemParse_outlinecolor(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Color_Parse, handle, window.outlineColor))
}

pub fn ItemParse_background(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let Some(temp) = parse_string(dc, handle) else {
        return qfalse;
    };
    let name = pool_string(dc, temp);
    let shader = dc.registerShaderNoMip(&name);
    dc.sh().item_mut(item).window.background = shader;
    qtrue
}

pub fn ItemParse_cinematic(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_String_Parse, handle, window.cinematicName))
}

pub fn ItemParse_doubleClick(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    if no_type_data(dc, item) {
        return qfalse;
    }

    // Found in the C: on a non-listbox item this writes past the item's
    // type data (see the top of this part).
    let Some(script) = parse_script(dc, handle) else {
        return qfalse;
    };
    if let Some(l) = list_data(dc.sh(), item) {
        l.doubleClick = script;
    }
    qtrue
}

pub fn ItemParse_onFocus(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Script_Parse, handle, onFocus))
}

pub fn ItemParse_leaveFocus(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Script_Parse, handle, leaveFocus))
}

pub fn ItemParse_mouseEnter(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Script_Parse, handle, mouseEnter))
}

pub fn ItemParse_mouseExit(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Script_Parse, handle, mouseExit))
}

pub fn ItemParse_mouseEnterText(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Script_Parse, handle, mouseEnterText))
}

pub fn ItemParse_mouseExitText(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Script_Parse, handle, mouseExitText))
}

pub fn ItemParse_action(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Script_Parse, handle, action))
}

pub fn ItemParse_special(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_Float_Parse, handle, special))
}

pub fn ItemParse_cvarTest(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, item_mut, item, PC_String_Parse, handle, cvarTest))
}

pub fn ItemParse_cvar(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    if !parse_into!(dc, item_mut, item, PC_String_Parse, handle, cvar) {
        return qfalse;
    }
    if let Some(e) = edit_data(dc.sh(), item) {
        e.minVal = -1.0;
        e.maxVal = -1.0;
        e.defVal = -1.0;
    }
    qtrue
}

pub fn ItemParse_maxChars(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    if no_type_data(dc, item) {
        return qfalse;
    }

    let Some(maxChars) = parse_int(dc, handle) else {
        return qfalse;
    };
    if let Some(e) = edit_data(dc.sh(), item) {
        e.maxChars = maxChars;
    }
    qtrue
}

pub fn ItemParse_maxPaintChars(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    if no_type_data(dc, item) {
        return qfalse;
    }

    let Some(maxChars) = parse_int(dc, handle) else {
        return qfalse;
    };
    if let Some(e) = edit_data(dc.sh(), item) {
        e.maxPaintChars = maxChars;
    }
    qtrue
}

pub fn ItemParse_cvarFloat(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    Item_ValidateTypeData(dc, item);
    if no_type_data(dc, item) {
        return qfalse;
    }
    if !parse_into!(dc, item_mut, item, PC_String_Parse, handle, cvar) {
        return qfalse;
    }
    let Some(defVal) = parse_float(dc, handle) else {
        return qfalse;
    };
    if let Some(e) = edit_data(dc.sh(), item) {
        e.defVal = defVal;
    }
    let Some(minVal) = parse_float(dc, handle) else {
        return qfalse;
    };
    if let Some(e) = edit_data(dc.sh(), item) {
        e.minVal = minVal;
    }
    let Some(maxVal) = parse_float(dc, handle) else {
        return qfalse;
    };
    if let Some(e) = edit_data(dc.sh(), item) {
        e.maxVal = maxVal;
    }
    qtrue
}

pub fn ItemParse_cvarStrList(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let mut token = pc_token_t::default();
    let mut pass: c_int;

    Item_ValidateTypeData(dc, item);
    if no_type_data(dc, item) {
        return qfalse;
    }
    // Found in the C: on a non-multi item this writes past the item's type
    // data (see the top of this part); the count is kept here too.
    let mut count: c_int = 0;
    if let Some(m) = multi_data(dc.sh(), item) {
        m.count = 0;
        m.strDef = qtrue;
    }

    if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] != b'{' as c_char {
        return qfalse;
    }

    pass = 0;
    loop {
        if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
            pc_source_error!(dc, handle, c"end of file inside menu item\n");
            return qfalse;
        }

        if token.string[0] == b'}' as c_char {
            return qtrue;
        }

        if token.string[0] == b',' as c_char || token.string[0] == b';' as c_char {
            continue;
        }

        let s = String_Alloc(dc, Some(&token_str(&token)));
        if pass == 0 {
            if let Some(m) = multi_data(dc.sh(), item) {
                m.cvarList[count as usize] = s;
            }
            pass = 1;
        } else {
            if let Some(m) = multi_data(dc.sh(), item) {
                m.cvarStr[count as usize] = s;
            }
            pass = 0;
            count += 1;
            if let Some(m) = multi_data(dc.sh(), item) {
                m.count = count;
            }
            if count >= MAX_MULTI_CVARS {
                return qfalse;
            }
        }
    }
}

pub fn ItemParse_cvarFloatList(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let mut token = pc_token_t::default();

    Item_ValidateTypeData(dc, item);
    if no_type_data(dc, item) {
        return qfalse;
    }
    // Found in the C: as in cvarStrList.
    let mut count: c_int = 0;
    if let Some(m) = multi_data(dc.sh(), item) {
        m.count = 0;
        m.strDef = qfalse;
    }

    if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] != b'{' as c_char {
        return qfalse;
    }

    loop {
        if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
            pc_source_error!(dc, handle, c"end of file inside menu item\n");
            return qfalse;
        }

        if token.string[0] == b'}' as c_char {
            return qtrue;
        }

        if token.string[0] == b',' as c_char || token.string[0] == b';' as c_char {
            continue;
        }

        let s = String_Alloc(dc, Some(&token_str(&token)));
        if let Some(m) = multi_data(dc.sh(), item) {
            m.cvarList[count as usize] = s;
        }
        let Some(value) = parse_float(dc, handle) else {
            return qfalse;
        };
        if let Some(m) = multi_data(dc.sh(), item) {
            m.cvarValue[count as usize] = value;
        }

        count += 1;
        if let Some(m) = multi_data(dc.sh(), item) {
            m.count = count;
        }
        if count >= MAX_MULTI_CVARS {
            return qfalse;
        }
    }
}

pub fn ItemParse_addColorRange(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let mut color = colorRangeDef_t::default();

    if PC_Float_Parse(dc, handle, &mut color.low) != 0
        && PC_Float_Parse(dc, handle, &mut color.high) != 0
        && PC_Color_Parse(dc, handle, &mut color.color) != 0
    {
        let it = dc.sh().item_mut(item);
        if it.numColors < MAX_COLOR_RANGES {
            it.colorRanges[it.numColors as usize] = color;
            it.numColors += 1;
        }
        return qtrue;
    }
    qfalse
}

pub fn ItemParse_ownerdrawFlag(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    let Some(i) = parse_int(dc, handle) else {
        return qfalse;
    };
    dc.sh().item_mut(item).window.ownerDrawFlags |= i;
    qtrue
}

pub fn ItemParse_enableCvar(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    if parse_into!(dc, item_mut, item, PC_Script_Parse, handle, enableCvar) {
        dc.sh().item_mut(item).cvarFlags = CVAR_ENABLE;
        return qtrue;
    }
    qfalse
}

pub fn ItemParse_disableCvar(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    if parse_into!(dc, item_mut, item, PC_Script_Parse, handle, enableCvar) {
        dc.sh().item_mut(item).cvarFlags = CVAR_DISABLE;
        return qtrue;
    }
    qfalse
}

pub fn ItemParse_showCvar(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    if parse_into!(dc, item_mut, item, PC_Script_Parse, handle, enableCvar) {
        dc.sh().item_mut(item).cvarFlags = CVAR_SHOW;
        return qtrue;
    }
    qfalse
}

pub fn ItemParse_hideCvar(dc: &mut dyn UiHost, item: ItemRef, handle: c_int) -> qboolean {
    if parse_into!(dc, item_mut, item, PC_Script_Parse, handle, enableCvar) {
        dc.sh().item_mut(item).cvarFlags = CVAR_HIDE;
        return qtrue;
    }
    qfalse
}

/// the C's itemParseKeywords
static ITEM_PARSE_KEYWORDS: [(&CStr, ItemKeywordFn); 62] = [
    (c"name", ItemParse_name),
    (c"text", ItemParse_text),
    (c"group", ItemParse_group),
    (c"asset_model", ItemParse_asset_model),
    (c"asset_shader", ItemParse_asset_shader),
    (c"model_origin", ItemParse_model_origin),
    (c"model_fovx", ItemParse_model_fovx),
    (c"model_fovy", ItemParse_model_fovy),
    (c"model_rotation", ItemParse_model_rotation),
    (c"model_angle", ItemParse_model_angle),
    (c"rect", ItemParse_rect),
    (c"style", ItemParse_style),
    (c"decoration", ItemParse_decoration),
    (c"notselectable", ItemParse_notselectable),
    (c"wrapped", ItemParse_wrapped),
    (c"autowrapped", ItemParse_autowrapped),
    (c"horizontalscroll", ItemParse_horizontalscroll),
    (c"type", ItemParse_type),
    (c"elementwidth", ItemParse_elementwidth),
    (c"elementheight", ItemParse_elementheight),
    (c"feeder", ItemParse_feeder),
    (c"elementtype", ItemParse_elementtype),
    (c"columns", ItemParse_columns),
    (c"border", ItemParse_border),
    (c"bordersize", ItemParse_bordersize),
    (c"visible", ItemParse_visible),
    (c"ownerdraw", ItemParse_ownerdraw),
    (c"align", ItemParse_align),
    (c"textalign", ItemParse_textalign),
    (c"textalignx", ItemParse_textalignx),
    (c"textaligny", ItemParse_textaligny),
    (c"textscale", ItemParse_textscale),
    (c"textstyle", ItemParse_textstyle),
    (c"backcolor", ItemParse_backcolor),
    (c"forecolor", ItemParse_forecolor),
    (c"bordercolor", ItemParse_bordercolor),
    (c"outlinecolor", ItemParse_outlinecolor),
    (c"background", ItemParse_background),
    (c"onFocus", ItemParse_onFocus),
    (c"leaveFocus", ItemParse_leaveFocus),
    (c"mouseEnter", ItemParse_mouseEnter),
    (c"mouseExit", ItemParse_mouseExit),
    (c"mouseEnterText", ItemParse_mouseEnterText),
    (c"mouseExitText", ItemParse_mouseExitText),
    (c"action", ItemParse_action),
    (c"special", ItemParse_special),
    (c"cvar", ItemParse_cvar),
    (c"maxChars", ItemParse_maxChars),
    (c"maxPaintChars", ItemParse_maxPaintChars),
    (c"focusSound", ItemParse_focusSound),
    (c"cvarFloat", ItemParse_cvarFloat),
    (c"cvarStrList", ItemParse_cvarStrList),
    (c"cvarFloatList", ItemParse_cvarFloatList),
    (c"addColorRange", ItemParse_addColorRange),
    (c"ownerdrawFlag", ItemParse_ownerdrawFlag),
    (c"enableCvar", ItemParse_enableCvar),
    (c"cvarTest", ItemParse_cvarTest),
    (c"disableCvar", ItemParse_disableCvar),
    (c"showCvar", ItemParse_showCvar),
    (c"hideCvar", ItemParse_hideCvar),
    (c"cinematic", ItemParse_cinematic),
    (c"doubleclick", ItemParse_doubleClick),
];

/*
===============
Item_Parse
===============
*/
pub fn Item_Parse(dc: &mut dyn UiHost, handle: c_int, item: ItemRef) -> qboolean {
    let mut token = pc_token_t::default();

    if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] != b'{' as c_char {
        return qfalse;
    }
    loop {
        if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
            pc_source_error!(dc, handle, c"end of file inside menu item\n");
            return qfalse;
        }

        if token.string[0] == b'}' as c_char {
            return qtrue;
        }

        let Some(func) = keyword_find(&ITEM_PARSE_KEYWORDS, &token_str(&token)) else {
            pc_source_error!(dc, handle, c"unknown menu item keyword %s", &token_str(&token));
            continue;
        };
        if func(dc, item, handle) == 0 {
            pc_source_error!(dc, handle, c"couldn't parse menu item keyword %s", &token_str(&token));
            return qfalse;
        }
    }
}

// Item_InitControls
// init's special control types
pub fn Item_InitControls(dc: &mut dyn UiHost, item: ItemRef) {
    let it = dc.sh().item_mut(item);
    if it.type_ == ITEM_TYPE_LISTBOX {
        it.cursorPos = 0;
        if let TypeData::ListBox(l) = &mut it.typeData {
            l.cursorPos = 0;
            l.startPos = 0;
            l.endPos = 0;
            l.cursorPos = 0;
        }
    }
}

/*
===============
Menu Keyword Parse functions
===============
*/

pub fn MenuParse_font(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let Some(font) = parse_string(dc, handle) else {
        return qfalse;
    };
    dc.sh().menu_mut(menu).font = font;
    if dc.sh().DC.Assets.fontRegistered == 0 {
        let name = pool_string(dc, font);
        let mut textFont = dc.sh().DC.Assets.textFont;
        dc.registerFont(&name, 48, &mut textFont);
        dc.sh().DC.Assets.textFont = textFont;
        dc.sh().DC.Assets.fontRegistered = qtrue;
    }
    qtrue
}

pub fn MenuParse_name(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    // (the C's test of the name against "main" has no effect: its body is
    // a comment)
    b2q(parse_into!(dc, menu_mut, menu, PC_String_Parse, handle, window.name))
}

pub fn MenuParse_fullscreen(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    // bk001206 - cast qboolean
    let Some(i) = parse_int(dc, handle) else {
        return qfalse;
    };
    dc.sh().menu_mut(menu).fullScreen = i as qboolean;
    qtrue
}

pub fn MenuParse_rect(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Rect_Parse, handle, window.rect))
}

pub fn MenuParse_style(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Int_Parse, handle, window.style))
}

pub fn MenuParse_visible(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let Some(i) = parse_int(dc, handle) else {
        return qfalse;
    };
    if i != 0 {
        dc.sh().menu_mut(menu).window.flags |= WINDOW_VISIBLE;
    }
    qtrue
}

pub fn MenuParse_onOpen(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Script_Parse, handle, onOpen))
}

pub fn MenuParse_onClose(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Script_Parse, handle, onClose))
}

pub fn MenuParse_onESC(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Script_Parse, handle, onESC))
}

pub fn MenuParse_border(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Int_Parse, handle, window.border))
}

pub fn MenuParse_borderSize(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Float_Parse, handle, window.borderSize))
}

pub fn MenuParse_backcolor(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let mut i: usize = 0;
    while i < 4 {
        let Some(f) = parse_float(dc, handle) else {
            return qfalse;
        };
        dc.sh().menu_mut(menu).window.backColor[i] = f;
        i += 1;
    }
    qtrue
}

pub fn MenuParse_forecolor(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let mut i: usize = 0;
    while i < 4 {
        let Some(f) = parse_float(dc, handle) else {
            return qfalse;
        };
        let m = dc.sh().menu_mut(menu);
        m.window.foreColor[i] = f;
        m.window.flags |= WINDOW_FORECOLORSET;
        i += 1;
    }
    qtrue
}

pub fn MenuParse_bordercolor(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let mut i: usize = 0;
    while i < 4 {
        let Some(f) = parse_float(dc, handle) else {
            return qfalse;
        };
        dc.sh().menu_mut(menu).window.borderColor[i] = f;
        i += 1;
    }
    qtrue
}

pub fn MenuParse_focuscolor(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let mut i: usize = 0;
    while i < 4 {
        let Some(f) = parse_float(dc, handle) else {
            return qfalse;
        };
        dc.sh().menu_mut(menu).focusColor[i] = f;
        i += 1;
    }
    qtrue
}

pub fn MenuParse_disablecolor(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let mut i: usize = 0;
    while i < 4 {
        let Some(f) = parse_float(dc, handle) else {
            return qfalse;
        };
        dc.sh().menu_mut(menu).disableColor[i] = f;
        i += 1;
    }
    qtrue
}

pub fn MenuParse_outlinecolor(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Color_Parse, handle, window.outlineColor))
}

pub fn MenuParse_background(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let Some(buff) = parse_string(dc, handle) else {
        return qfalse;
    };
    let name = pool_string(dc, buff);
    let shader = dc.registerShaderNoMip(&name);
    dc.sh().menu_mut(menu).window.background = shader;
    qtrue
}

pub fn MenuParse_cinematic(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_String_Parse, handle, window.cinematicName))
}

pub fn MenuParse_ownerdrawFlag(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let Some(i) = parse_int(dc, handle) else {
        return qfalse;
    };
    dc.sh().menu_mut(menu).window.ownerDrawFlags |= i;
    qtrue
}

pub fn MenuParse_ownerdraw(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Int_Parse, handle, window.ownerDraw))
}

// decoration
pub fn MenuParse_popup(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let _ = handle;
    dc.sh().menu_mut(menu).window.flags |= WINDOW_POPUP;
    qtrue
}

pub fn MenuParse_outOfBounds(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let _ = handle;
    dc.sh().menu_mut(menu).window.flags |= WINDOW_OOB_CLICK;
    qtrue
}

pub fn MenuParse_soundLoop(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_String_Parse, handle, soundName))
}

pub fn MenuParse_fadeClamp(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Float_Parse, handle, fadeClamp))
}

pub fn MenuParse_fadeAmount(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Float_Parse, handle, fadeAmount))
}

pub fn MenuParse_fadeCycle(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    b2q(parse_into!(dc, menu_mut, menu, PC_Int_Parse, handle, fadeCycle))
}

pub fn MenuParse_itemDef(dc: &mut dyn UiHost, menu: MenuRef, handle: c_int) -> qboolean {
    let n = dc.sh().menu(menu).itemCount;
    if n < MAX_MENUITEMS {
        // Found in the C: UI_Alloc returns NULL when the pool is full, and
        // the C then clears a NULL item in Item_Init.
        if !UI_Alloc(dc, 616 /* the C's sizeof(itemDef_t): the pool is the C's accounting */) {
            return qfalse;
        }
        let items = &mut dc.sh().menu_mut(menu).items;
        items.truncate(n as usize);
        items.push(itemDef_t::default());
        let item = ItemRef::new(menu, n as usize);
        Item_Init(dc, item);
        if Item_Parse(dc, handle, item) == 0 {
            return qfalse;
        }
        Item_InitControls(dc, item);
        let m = dc.sh().menu_mut(menu);
        m.itemCount += 1;
        m.items[n as usize].parent = Idx::some(menu);
    }
    qtrue
}

/// the C's menuParseKeywords
static MENU_PARSE_KEYWORDS: [(&CStr, MenuKeywordFn); 28] = [
    (c"font", MenuParse_font),
    (c"name", MenuParse_name),
    (c"fullscreen", MenuParse_fullscreen),
    (c"rect", MenuParse_rect),
    (c"style", MenuParse_style),
    (c"visible", MenuParse_visible),
    (c"onOpen", MenuParse_onOpen),
    (c"onClose", MenuParse_onClose),
    (c"onESC", MenuParse_onESC),
    (c"border", MenuParse_border),
    (c"borderSize", MenuParse_borderSize),
    (c"backcolor", MenuParse_backcolor),
    (c"forecolor", MenuParse_forecolor),
    (c"bordercolor", MenuParse_bordercolor),
    (c"focuscolor", MenuParse_focuscolor),
    (c"disablecolor", MenuParse_disablecolor),
    (c"outlinecolor", MenuParse_outlinecolor),
    (c"background", MenuParse_background),
    (c"ownerdraw", MenuParse_ownerdraw),
    (c"ownerdrawFlag", MenuParse_ownerdrawFlag),
    (c"outOfBoundsClick", MenuParse_outOfBounds),
    (c"soundLoop", MenuParse_soundLoop),
    (c"itemDef", MenuParse_itemDef),
    (c"cinematic", MenuParse_cinematic),
    (c"popup", MenuParse_popup),
    (c"fadeClamp", MenuParse_fadeClamp),
    (c"fadeCycle", MenuParse_fadeCycle),
    (c"fadeAmount", MenuParse_fadeAmount),
];

/*
===============
Menu_Parse
===============
*/
pub fn Menu_Parse(dc: &mut dyn UiHost, handle: c_int, menu: MenuRef) -> qboolean {
    let mut token = pc_token_t::default();

    if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] != b'{' as c_char {
        return qfalse;
    }

    loop {
        token = pc_token_t::default();
        if dc.trap_PC_ReadToken(handle, &mut token) == 0 {
            pc_source_error!(dc, handle, c"end of file inside menu\n");
            return qfalse;
        }

        if token.string[0] == b'}' as c_char {
            return qtrue;
        }

        let Some(func) = keyword_find(&MENU_PARSE_KEYWORDS, &token_str(&token)) else {
            pc_source_error!(dc, handle, c"unknown menu keyword %s", &token_str(&token));
            continue;
        };
        if func(dc, menu, handle) == 0 {
            pc_source_error!(dc, handle, c"couldn't parse menu keyword %s", &token_str(&token));
            return qfalse;
        }
    }
}

/*
===============
Menu_New
===============
*/
pub fn Menu_New(dc: &mut dyn UiHost, handle: c_int) {
    let menu = dc.sh().menuCount;
    if menu < MAX_MENUS {
        let menu = menu as MenuRef;
        Menu_Init(dc, menu);
        if Menu_Parse(dc, handle, menu) != 0 {
            Menu_PostParse(dc, menu);
            dc.sh().menuCount += 1;
        }
    }
}

pub fn Menu_Count(dc: &mut dyn UiHost) -> c_int {
    dc.sh().menuCount
}

pub fn Menu_PaintAll(dc: &mut dyn UiHost) {
    let mut i: c_int;
    if let Some(f) = dc.sh().captureFunc {
        f(dc);
    }

    i = 0;
    while i < Menu_Count(dc) {
        Menu_Paint(dc, i as MenuRef, qfalse);
        i += 1;
    }

    if dc.sh().debugMode != 0 {
        let v: vec4_t = [1.0, 1.0, 1.0, 1.0];
        let fps = va!(c"fps: %f", dc.sh().DC.FPS as f64);
        dc.drawText(5.0, 25.0, 0.5, &v, &fps, 0.0, 0, 0);
    }
}

pub fn Menu_Reset(dc: &mut dyn UiHost) {
    dc.sh().menuCount = 0;
}

#[allow(dead_code)] // the missionpack cgame's; the ui (q3ui-mp) does not call it
/// The number in Menus of the menu under (x, y).
pub fn Display_CaptureItem(dc: &mut dyn UiHost, x: c_int, y: c_int) -> Idx {
    let mut i: c_int;

    i = 0;
    while i < dc.sh().menuCount {
        // turn off focus each item
        // menu->items[i].window.flags &= ~WINDOW_HASFOCUS;
        let rect = dc.sh().Menus[i as usize].window.rect;
        if Rect_ContainsPoint(&rect, x as f32, y as f32) != 0 {
            return Idx::some(i as usize);
        }
        i += 1;
    }
    Idx::NONE
}

// FIXME:
/// `p`: a number in Menus, from Display_CaptureItem.
pub fn Display_MouseMove(dc: &mut dyn UiHost, p: Idx, x: c_int, y: c_int) -> qboolean {
    let mut i: c_int;

    match p.get() {
        None => {
            if let Some(menu) = Menu_GetFocused(dc) {
                if dc.sh().menu(menu).window.flags & WINDOW_POPUP != 0 {
                    Menu_HandleMouseMove(dc, menu, x as f32, y as f32);
                    return qtrue;
                }
            }
            i = 0;
            while i < dc.sh().menuCount {
                Menu_HandleMouseMove(dc, i as MenuRef, x as f32, y as f32);
                i += 1;
            }
        }
        Some(menu) => {
            let m = dc.sh().menu_mut(menu);
            m.window.rect.x += x as f32;
            m.window.rect.y += y as f32;
            Menu_UpdatePosition(dc, menu);
        }
    }
    qtrue
}

#[allow(dead_code)] // the missionpack cgame's; the ui (q3ui-mp) does not call it
pub fn Display_CursorType(dc: &mut dyn UiHost, x: c_int, y: c_int) -> c_int {
    let mut i: c_int;
    i = 0;
    while i < dc.sh().menuCount {
        let mut r2 = rectDef_t::default();
        r2.x = dc.sh().Menus[i as usize].window.rect.x - 3.0;
        r2.y = dc.sh().Menus[i as usize].window.rect.y - 3.0;
        r2.h = 7.0;
        r2.w = r2.h;
        if Rect_ContainsPoint(&r2, x as f32, y as f32) != 0 {
            return CURSOR_SIZER;
        }
        i += 1;
    }
    CURSOR_ARROW
}

#[allow(dead_code)] // the missionpack cgame's; the ui (q3ui-mp) does not call it
pub fn Display_HandleKey(dc: &mut dyn UiHost, key: c_int, down: qboolean, x: c_int, y: c_int) {
    let mut menu = Display_CaptureItem(dc, x, y).get();
    if menu.is_none() {
        menu = Menu_GetFocused(dc);
    }
    if let Some(menu) = menu {
        Menu_HandleKey(dc, menu, key, down);
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
fn Window_CacheContents(dc: &mut dyn UiHost, window: WinRef) {
    let cinematicName = match window {
        WinRef::Menu(m) => dc.sh().menu(m).window.cinematicName,
        WinRef::Item(i) => dc.sh().item(i).window.cinematicName,
    };
    if cinematicName.is_some() {
        let name = pool_string(dc, cinematicName);
        let cin = dc.playCinematic(&name, 0.0, 0.0, 0.0, 0.0);
        dc.stopCinematic(cin);
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
fn Item_CacheContents(dc: &mut dyn UiHost, item: ItemRef) {
    Window_CacheContents(dc, WinRef::Item(item));
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
fn Menu_CacheContents(dc: &mut dyn UiHost, menu: MenuRef) {
    let mut i: c_int;
    Window_CacheContents(dc, WinRef::Menu(menu));
    i = 0;
    while i < dc.sh().menu(menu).itemCount {
        Item_CacheContents(dc, ItemRef::new(menu, i as usize));
        i += 1;
    }

    if let Some(soundName) = dc.sh().menu(menu).soundName {
        let name = pool_string(dc, Some(soundName));
        if !name.as_bytes().is_empty() {
            dc.registerSound(&name, qfalse);
        }
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub fn Display_CacheAll(dc: &mut dyn UiHost) {
    let mut i: c_int;
    i = 0;
    while i < dc.sh().menuCount {
        Menu_CacheContents(dc, i as MenuRef);
        i += 1;
    }
}

fn Menu_OverActiveItem(dc: &mut dyn UiHost, menu: MenuRef, x: f32, y: f32) -> qboolean {
    let (flags, rect) = {
        let m = dc.sh().menu(menu);
        (m.window.flags, m.window.rect)
    };
    if flags & (WINDOW_VISIBLE | WINDOW_FORCED) != 0 {
        if Rect_ContainsPoint(&rect, x, y) != 0 {
            let mut i: c_int;
            i = 0;
            while i < dc.sh().menu(menu).itemCount {
                let it = ItemRef::new(menu, i as usize);
                i += 1;
                // turn off focus each item
                // menu->items[i].window.flags &= ~WINDOW_HASFOCUS;

                let (iflags, irect, type_, has_text) = {
                    let d = dc.sh().item(it);
                    (d.window.flags, d.window.rect, d.type_, d.text.is_some())
                };
                if iflags & (WINDOW_VISIBLE | WINDOW_FORCED) == 0 {
                    continue;
                }

                if iflags & WINDOW_DECORATION != 0 {
                    continue;
                }

                if Rect_ContainsPoint(&irect, x, y) != 0 {
                    if type_ == ITEM_TYPE_TEXT && has_text {
                        let corrected = Item_CorrectedTextRect(dc, it);
                        if Rect_ContainsPoint(&corrected, x, y) != 0 {
                            return qtrue;
                        } else {
                            continue;
                        }
                    } else {
                        return qtrue;
                    }
                }
            }
        }
    }
    qfalse
}
