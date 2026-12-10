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
//   next allocations of memoryPool. That is kept (the bytes land where the
//   C puts them), but where such a write would run past the end of
//   memoryPool itself the parser returns qfalse instead (typeData_write_ok).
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

/// A keyword's parser: an ItemParse_* (or MenuParse_*, which takes the
/// menuDef_t as its first argument) function.
type KeywordFn = unsafe extern "C-unwind" fn(item: *mut itemDef_t, handle: c_int) -> qboolean;

/// The parser of a keyword, by Q_stricmp as the C's KeywordHash_Find
/// compares (the C finds it through a hash of the lower-cased keyword;
/// the tables have no two keywords equal but for case, so the first match
/// is the only one).
unsafe fn keyword_find(table: &[(&CStr, KeywordFn)], keyword: *const c_char) -> Option<KeywordFn> {
    table.iter().find(|k| Q_stricmp(k.0.as_ptr(), keyword) == 0).map(|k| k.1)
}

// Not in the C: whether `size` bytes at `p` can be written as the C writes
// them. A pointer into memoryPool must keep the write inside the pool (the
// C runs past its end); any other pointer is taken as it is.
unsafe fn typeData_write_ok(p: *const c_void, size: usize) -> bool {
    let start = sh().memoryPool.as_ptr() as usize;
    let end = start + sh().memoryPool.len() * 16;
    let p = p as usize;
    if p >= start && p < end {
        return p + size <= end;
    }
    true
}

/*
===============
Item Keyword Parse functions
===============
*/

// name <string>
pub unsafe extern "C-unwind" fn ItemParse_name(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_String_Parse(handle, addr_of_mut!((*item).window.name)) == 0 {
        return qfalse;
    }
    qtrue
}

// name <string>
pub unsafe extern "C-unwind" fn ItemParse_focusSound(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut temp: *const c_char = null();
    if PC_String_Parse(handle, &mut temp) == 0 {
        return qfalse;
    }
    (*item).focusSound = (*sh().DC).registerSound.unwrap()(temp, qfalse);
    qtrue
}

// text <string>
pub unsafe extern "C-unwind" fn ItemParse_text(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_String_Parse(handle, addr_of_mut!((*item).text)) == 0 {
        return qfalse;
    }
    qtrue
}

// group <string>
pub unsafe extern "C-unwind" fn ItemParse_group(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_String_Parse(handle, addr_of_mut!((*item).window.group)) == 0 {
        return qfalse;
    }
    qtrue
}

// asset_model <string>
pub unsafe extern "C-unwind" fn ItemParse_asset_model(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut temp: *const c_char = null();
    let modelPtr: *mut modelDef_t;
    Item_ValidateTypeData(item);
    modelPtr = (*item).typeData as *mut modelDef_t;
    // Found in the C: no NULL check before the write through modelPtr.
    if modelPtr.is_null() {
        return qfalse;
    }

    if PC_String_Parse(handle, &mut temp) == 0 {
        return qfalse;
    }
    (*item).asset = (*sh().DC).registerModel.unwrap()(temp);
    (*modelPtr).angle = rand() % 360;
    qtrue
}

// asset_shader <string>
pub unsafe extern "C-unwind" fn ItemParse_asset_shader(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut temp: *const c_char = null();

    if PC_String_Parse(handle, &mut temp) == 0 {
        return qfalse;
    }
    (*item).asset = (*sh().DC).registerShaderNoMip.unwrap()(temp);
    qtrue
}

// model_origin <number> <number> <number>
pub unsafe extern "C-unwind" fn ItemParse_model_origin(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let modelPtr: *mut modelDef_t;
    Item_ValidateTypeData(item);
    modelPtr = (*item).typeData as *mut modelDef_t;
    // Found in the C: no NULL check before the writes through modelPtr.
    if modelPtr.is_null() {
        return qfalse;
    }

    if PC_Float_Parse(handle, addr_of_mut!((*modelPtr).origin[0])) != 0 {
        if PC_Float_Parse(handle, addr_of_mut!((*modelPtr).origin[1])) != 0 {
            if PC_Float_Parse(handle, addr_of_mut!((*modelPtr).origin[2])) != 0 {
                return qtrue;
            }
        }
    }
    qfalse
}

// model_fovx <number>
pub unsafe extern "C-unwind" fn ItemParse_model_fovx(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let modelPtr: *mut modelDef_t;
    Item_ValidateTypeData(item);
    modelPtr = (*item).typeData as *mut modelDef_t;
    // Found in the C: no NULL check before the write through modelPtr.
    if modelPtr.is_null() {
        return qfalse;
    }

    if PC_Float_Parse(handle, addr_of_mut!((*modelPtr).fov_x)) == 0 {
        return qfalse;
    }
    qtrue
}

// model_fovy <number>
pub unsafe extern "C-unwind" fn ItemParse_model_fovy(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let modelPtr: *mut modelDef_t;
    Item_ValidateTypeData(item);
    modelPtr = (*item).typeData as *mut modelDef_t;
    // Found in the C: no NULL check before the write through modelPtr.
    if modelPtr.is_null() {
        return qfalse;
    }

    if PC_Float_Parse(handle, addr_of_mut!((*modelPtr).fov_y)) == 0 {
        return qfalse;
    }
    qtrue
}

// model_rotation <integer>
pub unsafe extern "C-unwind" fn ItemParse_model_rotation(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let modelPtr: *mut modelDef_t;
    Item_ValidateTypeData(item);
    modelPtr = (*item).typeData as *mut modelDef_t;
    // Found in the C: no NULL check before the write through modelPtr.
    if modelPtr.is_null() {
        return qfalse;
    }

    if PC_Int_Parse(handle, addr_of_mut!((*modelPtr).rotationSpeed)) == 0 {
        return qfalse;
    }
    qtrue
}

// model_angle <integer>
pub unsafe extern "C-unwind" fn ItemParse_model_angle(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let modelPtr: *mut modelDef_t;
    Item_ValidateTypeData(item);
    modelPtr = (*item).typeData as *mut modelDef_t;
    // Found in the C: no NULL check before the write through modelPtr.
    if modelPtr.is_null() {
        return qfalse;
    }

    if PC_Int_Parse(handle, addr_of_mut!((*modelPtr).angle)) == 0 {
        return qfalse;
    }
    qtrue
}

// rect <rectangle>
pub unsafe extern "C-unwind" fn ItemParse_rect(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Rect_Parse(handle, addr_of_mut!((*item).window.rectClient)) == 0 {
        return qfalse;
    }
    qtrue
}

// style <integer>
pub unsafe extern "C-unwind" fn ItemParse_style(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).window.style)) == 0 {
        return qfalse;
    }
    qtrue
}

// decoration
pub unsafe extern "C-unwind" fn ItemParse_decoration(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    (*item).window.flags |= WINDOW_DECORATION;
    qtrue
}

// notselectable
pub unsafe extern "C-unwind" fn ItemParse_notselectable(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    let listPtr: *mut listBoxDef_t;
    Item_ValidateTypeData(item);
    listPtr = (*item).typeData as *mut listBoxDef_t;
    if (*item).type_ == ITEM_TYPE_LISTBOX && !listPtr.is_null() {
        (*listPtr).notselectable = qtrue;
    }
    qtrue
}

// manually wrapped
pub unsafe extern "C-unwind" fn ItemParse_wrapped(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    (*item).window.flags |= WINDOW_WRAPPED;
    qtrue
}

// auto wrapped
pub unsafe extern "C-unwind" fn ItemParse_autowrapped(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    (*item).window.flags |= WINDOW_AUTOWRAPPED;
    qtrue
}

// horizontalscroll
pub unsafe extern "C-unwind" fn ItemParse_horizontalscroll(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    (*item).window.flags |= WINDOW_HORIZONTAL;
    qtrue
}

// type <integer>
pub unsafe extern "C-unwind" fn ItemParse_type(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).type_)) == 0 {
        return qfalse;
    }
    Item_ValidateTypeData(item);
    qtrue
}

// elementwidth, used for listbox image elements
// uses textalignx for storage
pub unsafe extern "C-unwind" fn ItemParse_elementwidth(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let listPtr: *mut listBoxDef_t;

    Item_ValidateTypeData(item);
    listPtr = (*item).typeData as *mut listBoxDef_t;
    // Found in the C: no NULL check before the write through listPtr.
    if listPtr.is_null() {
        return qfalse;
    }
    if PC_Float_Parse(handle, addr_of_mut!((*listPtr).elementWidth)) == 0 {
        return qfalse;
    }
    qtrue
}

// elementheight, used for listbox image elements
// uses textaligny for storage
pub unsafe extern "C-unwind" fn ItemParse_elementheight(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let listPtr: *mut listBoxDef_t;

    Item_ValidateTypeData(item);
    listPtr = (*item).typeData as *mut listBoxDef_t;
    // Found in the C: no NULL check before the write through listPtr.
    if listPtr.is_null() {
        return qfalse;
    }
    if PC_Float_Parse(handle, addr_of_mut!((*listPtr).elementHeight)) == 0 {
        return qfalse;
    }
    qtrue
}

// feeder <float>
pub unsafe extern "C-unwind" fn ItemParse_feeder(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).special)) == 0 {
        return qfalse;
    }
    qtrue
}

// elementtype, used to specify what type of elements a listbox contains
// uses textstyle for storage
pub unsafe extern "C-unwind" fn ItemParse_elementtype(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let listPtr: *mut listBoxDef_t;

    Item_ValidateTypeData(item);
    if (*item).typeData.is_null() {
        return qfalse;
    }
    listPtr = (*item).typeData as *mut listBoxDef_t;
    if PC_Int_Parse(handle, addr_of_mut!((*listPtr).elementStyle)) == 0 {
        return qfalse;
    }
    qtrue
}

// columns sets a number of columns and an x pos and width per..
pub unsafe extern "C-unwind" fn ItemParse_columns(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut num: c_int = 0;
    let mut i: c_int;
    let listPtr: *mut listBoxDef_t;

    Item_ValidateTypeData(item);
    if (*item).typeData.is_null() {
        return qfalse;
    }
    listPtr = (*item).typeData as *mut listBoxDef_t;
    if PC_Int_Parse(handle, &mut num) != 0 {
        if num > MAX_LB_COLUMNS {
            num = MAX_LB_COLUMNS;
        }
        // Found in the C: on a non-listbox item this can write past
        // memoryPool (see the top of this part).
        if !typeData_write_ok(addr_of!((*listPtr).numColumns) as *const c_void, core::mem::size_of::<c_int>()) {
            return qfalse;
        }
        (*listPtr).numColumns = num;
        i = 0;
        while i < num {
            let mut pos: c_int = 0;
            let mut width: c_int = 0;
            let mut maxChars: c_int = 0;

            if PC_Int_Parse(handle, &mut pos) != 0
                && PC_Int_Parse(handle, &mut width) != 0
                && PC_Int_Parse(handle, &mut maxChars) != 0
            {
                let col = addr_of_mut!((*listPtr).columnInfo[i as usize]);
                // Found in the C: as above.
                if !typeData_write_ok(col as *const c_void, core::mem::size_of::<columnInfo_t>()) {
                    return qfalse;
                }
                (*col).pos = pos;
                (*col).width = width;
                (*col).maxChars = maxChars;
            } else {
                return qfalse;
            }
            i += 1;
        }
    } else {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_border(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).window.border)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_bordersize(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).window.borderSize)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_visible(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int = 0;

    if PC_Int_Parse(handle, &mut i) == 0 {
        return qfalse;
    }
    if i != 0 {
        (*item).window.flags |= WINDOW_VISIBLE;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_ownerdraw(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).window.ownerDraw)) == 0 {
        return qfalse;
    }
    (*item).type_ = ITEM_TYPE_OWNERDRAW;
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_align(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).alignment)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_textalign(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).textalignment)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_textalignx(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).textalignx)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_textaligny(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).textaligny)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_textscale(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).textscale)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_textstyle(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).textStyle)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_backcolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int;
    let mut f: f32 = 0.0;

    i = 0;
    while i < 4 {
        if PC_Float_Parse(handle, &mut f) == 0 {
            return qfalse;
        }
        (*item).window.backColor[i as usize] = f;
        i += 1;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_forecolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int;
    let mut f: f32 = 0.0;

    i = 0;
    while i < 4 {
        if PC_Float_Parse(handle, &mut f) == 0 {
            return qfalse;
        }
        (*item).window.foreColor[i as usize] = f;
        (*item).window.flags |= WINDOW_FORECOLORSET;
        i += 1;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_bordercolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int;
    let mut f: f32 = 0.0;

    i = 0;
    while i < 4 {
        if PC_Float_Parse(handle, &mut f) == 0 {
            return qfalse;
        }
        (*item).window.borderColor[i as usize] = f;
        i += 1;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_outlinecolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Color_Parse(handle, addr_of_mut!((*item).window.outlineColor)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_background(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut temp: *const c_char = null();

    if PC_String_Parse(handle, &mut temp) == 0 {
        return qfalse;
    }
    (*item).window.background = (*sh().DC).registerShaderNoMip.unwrap()(temp);
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_cinematic(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_String_Parse(handle, addr_of_mut!((*item).window.cinematicName)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_doubleClick(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let listPtr: *mut listBoxDef_t;

    Item_ValidateTypeData(item);
    if (*item).typeData.is_null() {
        return qfalse;
    }

    listPtr = (*item).typeData as *mut listBoxDef_t;

    // Found in the C: on a non-listbox item this can write past memoryPool
    // (see the top of this part).
    if !typeData_write_ok(addr_of!((*listPtr).doubleClick) as *const c_void, core::mem::size_of::<*const c_char>()) {
        return qfalse;
    }
    if PC_Script_Parse(handle, addr_of_mut!((*listPtr).doubleClick)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_onFocus(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).onFocus)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_leaveFocus(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).leaveFocus)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_mouseEnter(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).mouseEnter)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_mouseExit(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).mouseExit)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_mouseEnterText(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).mouseEnterText)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_mouseExitText(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).mouseExitText)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_action(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).action)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_special(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).special)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_cvarTest(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_String_Parse(handle, addr_of_mut!((*item).cvarTest)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_cvar(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let editPtr: *mut editFieldDef_t;

    Item_ValidateTypeData(item);
    if PC_String_Parse(handle, addr_of_mut!((*item).cvar)) == 0 {
        return qfalse;
    }
    if !(*item).typeData.is_null() {
        editPtr = (*item).typeData as *mut editFieldDef_t;
        (*editPtr).minVal = -1.0;
        (*editPtr).maxVal = -1.0;
        (*editPtr).defVal = -1.0;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_maxChars(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let editPtr: *mut editFieldDef_t;
    let mut maxChars: c_int = 0;

    Item_ValidateTypeData(item);
    if (*item).typeData.is_null() {
        return qfalse;
    }

    if PC_Int_Parse(handle, &mut maxChars) == 0 {
        return qfalse;
    }
    editPtr = (*item).typeData as *mut editFieldDef_t;
    (*editPtr).maxChars = maxChars;
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_maxPaintChars(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let editPtr: *mut editFieldDef_t;
    let mut maxChars: c_int = 0;

    Item_ValidateTypeData(item);
    if (*item).typeData.is_null() {
        return qfalse;
    }

    if PC_Int_Parse(handle, &mut maxChars) == 0 {
        return qfalse;
    }
    editPtr = (*item).typeData as *mut editFieldDef_t;
    (*editPtr).maxPaintChars = maxChars;
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_cvarFloat(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let editPtr: *mut editFieldDef_t;

    Item_ValidateTypeData(item);
    if (*item).typeData.is_null() {
        return qfalse;
    }
    editPtr = (*item).typeData as *mut editFieldDef_t;
    if PC_String_Parse(handle, addr_of_mut!((*item).cvar)) != 0
        && PC_Float_Parse(handle, addr_of_mut!((*editPtr).defVal)) != 0
        && PC_Float_Parse(handle, addr_of_mut!((*editPtr).minVal)) != 0
        && PC_Float_Parse(handle, addr_of_mut!((*editPtr).maxVal)) != 0
    {
        return qtrue;
    }
    qfalse
}

pub unsafe extern "C-unwind" fn ItemParse_cvarStrList(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut token: pc_token_t = core::mem::zeroed();
    let multiPtr: *mut multiDef_t;
    let mut pass: c_int;

    Item_ValidateTypeData(item);
    if (*item).typeData.is_null() {
        return qfalse;
    }
    multiPtr = (*item).typeData as *mut multiDef_t;
    // Found in the C: on a non-multi item this can write past memoryPool
    // (see the top of this part).
    if !typeData_write_ok(addr_of!((*multiPtr).count) as *const c_void, 2 * core::mem::size_of::<c_int>()) {
        return qfalse;
    }
    (*multiPtr).count = 0;
    (*multiPtr).strDef = qtrue;

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] != b'{' as c_char {
        return qfalse;
    }

    pass = 0;
    loop {
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            pc_source_error!(handle, c!("end of file inside menu item\n"));
            return qfalse;
        }

        if token.string[0] == b'}' as c_char {
            return qtrue;
        }

        if token.string[0] == b',' as c_char || token.string[0] == b';' as c_char {
            continue;
        }

        if pass == 0 {
            let slot = addr_of_mut!((*multiPtr).cvarList[(*multiPtr).count as usize]);
            // Found in the C: as above.
            if !typeData_write_ok(slot as *const c_void, core::mem::size_of::<*const c_char>()) {
                return qfalse;
            }
            *slot = String_Alloc(token.string.as_ptr());
            pass = 1;
        } else {
            let slot = addr_of_mut!((*multiPtr).cvarStr[(*multiPtr).count as usize]);
            // Found in the C: as above.
            if !typeData_write_ok(slot as *const c_void, core::mem::size_of::<*const c_char>()) {
                return qfalse;
            }
            *slot = String_Alloc(token.string.as_ptr());
            pass = 0;
            (*multiPtr).count += 1;
            if (*multiPtr).count >= MAX_MULTI_CVARS {
                return qfalse;
            }
        }
    }
    #[allow(unreachable_code)]
    qfalse // bk001205 - LCC missing return value
}

pub unsafe extern "C-unwind" fn ItemParse_cvarFloatList(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut token: pc_token_t = core::mem::zeroed();
    let multiPtr: *mut multiDef_t;

    Item_ValidateTypeData(item);
    if (*item).typeData.is_null() {
        return qfalse;
    }
    multiPtr = (*item).typeData as *mut multiDef_t;
    // Found in the C: on a non-multi item this can write past memoryPool
    // (see the top of this part).
    if !typeData_write_ok(addr_of!((*multiPtr).count) as *const c_void, 2 * core::mem::size_of::<c_int>()) {
        return qfalse;
    }
    (*multiPtr).count = 0;
    (*multiPtr).strDef = qfalse;

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] != b'{' as c_char {
        return qfalse;
    }

    loop {
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            pc_source_error!(handle, c!("end of file inside menu item\n"));
            return qfalse;
        }

        if token.string[0] == b'}' as c_char {
            return qtrue;
        }

        if token.string[0] == b',' as c_char || token.string[0] == b';' as c_char {
            continue;
        }

        let slot = addr_of_mut!((*multiPtr).cvarList[(*multiPtr).count as usize]);
        let value = addr_of_mut!((*multiPtr).cvarValue[(*multiPtr).count as usize]);
        // Found in the C: as above.
        if !typeData_write_ok(slot as *const c_void, core::mem::size_of::<*const c_char>()) {
            return qfalse;
        }
        *slot = String_Alloc(token.string.as_ptr());
        // Found in the C: as above.
        if !typeData_write_ok(value as *const c_void, core::mem::size_of::<f32>()) {
            return qfalse;
        }
        if PC_Float_Parse(handle, value) == 0 {
            return qfalse;
        }

        (*multiPtr).count += 1;
        if (*multiPtr).count >= MAX_MULTI_CVARS {
            return qfalse;
        }
    }
    #[allow(unreachable_code)]
    qfalse // bk001205 - LCC missing return value
}

pub unsafe extern "C-unwind" fn ItemParse_addColorRange(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut color: colorRangeDef_t = core::mem::zeroed();

    if PC_Float_Parse(handle, &mut color.low) != 0
        && PC_Float_Parse(handle, &mut color.high) != 0
        && PC_Color_Parse(handle, &mut color.color) != 0
    {
        if (*item).numColors < MAX_COLOR_RANGES {
            memcpy(
                (addr_of_mut!((*item).colorRanges) as *mut colorRangeDef_t).offset((*item).numColors as isize) as *mut c_void,
                addr_of!(color) as *const c_void,
                core::mem::size_of::<colorRangeDef_t>(),
            );
            (*item).numColors += 1;
        }
        return qtrue;
    }
    qfalse
}

pub unsafe extern "C-unwind" fn ItemParse_ownerdrawFlag(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int = 0;
    if PC_Int_Parse(handle, &mut i) == 0 {
        return qfalse;
    }
    (*item).window.ownerDrawFlags |= i;
    qtrue
}

pub unsafe extern "C-unwind" fn ItemParse_enableCvar(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).enableCvar)) != 0 {
        (*item).cvarFlags = CVAR_ENABLE;
        return qtrue;
    }
    qfalse
}

pub unsafe extern "C-unwind" fn ItemParse_disableCvar(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).enableCvar)) != 0 {
        (*item).cvarFlags = CVAR_DISABLE;
        return qtrue;
    }
    qfalse
}

pub unsafe extern "C-unwind" fn ItemParse_showCvar(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).enableCvar)) != 0 {
        (*item).cvarFlags = CVAR_SHOW;
        return qtrue;
    }
    qfalse
}

pub unsafe extern "C-unwind" fn ItemParse_hideCvar(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).enableCvar)) != 0 {
        (*item).cvarFlags = CVAR_HIDE;
        return qtrue;
    }
    qfalse
}


/// the C's itemParseKeywords
static ITEM_PARSE_KEYWORDS: [(&CStr, KeywordFn); 62] = [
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
pub unsafe extern "C-unwind" fn Item_Parse(handle: c_int, item: *mut itemDef_t) -> qboolean {
    let mut token: pc_token_t = core::mem::zeroed();

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] != b'{' as c_char {
        return qfalse;
    }
    loop {
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            pc_source_error!(handle, c!("end of file inside menu item\n"));
            return qfalse;
        }

        if token.string[0] == b'}' as c_char {
            return qtrue;
        }

        let Some(func) = keyword_find(&ITEM_PARSE_KEYWORDS, token.string.as_ptr()) else {
            pc_source_error!(handle, c!("unknown menu item keyword %s"), token.string.as_ptr());
            continue;
        };
        if func(item, handle) == 0 {
            pc_source_error!(handle, c!("couldn't parse menu item keyword %s"), token.string.as_ptr());
            return qfalse;
        }
    }
    #[allow(unreachable_code)]
    qfalse // bk001205 - LCC missing return value
}

// Item_InitControls
// init's special control types
pub unsafe extern "C-unwind" fn Item_InitControls(item: *mut itemDef_t) {
    if item.is_null() {
        return;
    }
    if (*item).type_ == ITEM_TYPE_LISTBOX {
        let listPtr = (*item).typeData as *mut listBoxDef_t;
        (*item).cursorPos = 0;
        if !listPtr.is_null() {
            (*listPtr).cursorPos = 0;
            (*listPtr).startPos = 0;
            (*listPtr).endPos = 0;
            (*listPtr).cursorPos = 0;
        }
    }
}

/*
===============
Menu Keyword Parse functions
===============
*/

pub unsafe extern "C-unwind" fn MenuParse_font(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_String_Parse(handle, addr_of_mut!((*menu).font)) == 0 {
        return qfalse;
    }
    if (*sh().DC).Assets.fontRegistered == 0 {
        (*sh().DC).registerFont.unwrap()((*menu).font, 48, addr_of_mut!((*sh().DC).Assets.textFont));
        (*sh().DC).Assets.fontRegistered = qtrue;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_name(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_String_Parse(handle, addr_of_mut!((*menu).window.name)) == 0 {
        return qfalse;
    }
    if Q_stricmp((*menu).window.name, c!("main")) == 0 {
        // default main as having focus
        //menu->window.flags |= WINDOW_HASFOCUS;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_fullscreen(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Int_Parse(handle, addr_of_mut!((*menu).fullScreen) as *mut c_int) == 0 {
        // bk001206 - cast qboolean
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_rect(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Rect_Parse(handle, addr_of_mut!((*menu).window.rect)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_style(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Int_Parse(handle, addr_of_mut!((*menu).window.style)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_visible(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int = 0;
    let menu = item as *mut menuDef_t;

    if PC_Int_Parse(handle, &mut i) == 0 {
        return qfalse;
    }
    if i != 0 {
        (*menu).window.flags |= WINDOW_VISIBLE;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_onOpen(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Script_Parse(handle, addr_of_mut!((*menu).onOpen)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_onClose(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Script_Parse(handle, addr_of_mut!((*menu).onClose)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_onESC(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Script_Parse(handle, addr_of_mut!((*menu).onESC)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_border(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Int_Parse(handle, addr_of_mut!((*menu).window.border)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_borderSize(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Float_Parse(handle, addr_of_mut!((*menu).window.borderSize)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_backcolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int;
    let mut f: f32 = 0.0;
    let menu = item as *mut menuDef_t;

    i = 0;
    while i < 4 {
        if PC_Float_Parse(handle, &mut f) == 0 {
            return qfalse;
        }
        (*menu).window.backColor[i as usize] = f;
        i += 1;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_forecolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int;
    let mut f: f32 = 0.0;
    let menu = item as *mut menuDef_t;

    i = 0;
    while i < 4 {
        if PC_Float_Parse(handle, &mut f) == 0 {
            return qfalse;
        }
        (*menu).window.foreColor[i as usize] = f;
        (*menu).window.flags |= WINDOW_FORECOLORSET;
        i += 1;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_bordercolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int;
    let mut f: f32 = 0.0;
    let menu = item as *mut menuDef_t;

    i = 0;
    while i < 4 {
        if PC_Float_Parse(handle, &mut f) == 0 {
            return qfalse;
        }
        (*menu).window.borderColor[i as usize] = f;
        i += 1;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_focuscolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int;
    let mut f: f32 = 0.0;
    let menu = item as *mut menuDef_t;

    i = 0;
    while i < 4 {
        if PC_Float_Parse(handle, &mut f) == 0 {
            return qfalse;
        }
        (*menu).focusColor[i as usize] = f;
        i += 1;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_disablecolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int;
    let mut f: f32 = 0.0;
    let menu = item as *mut menuDef_t;
    i = 0;
    while i < 4 {
        if PC_Float_Parse(handle, &mut f) == 0 {
            return qfalse;
        }
        (*menu).disableColor[i as usize] = f;
        i += 1;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_outlinecolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Color_Parse(handle, addr_of_mut!((*menu).window.outlineColor)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_background(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut buff: *const c_char = null();
    let menu = item as *mut menuDef_t;

    if PC_String_Parse(handle, &mut buff) == 0 {
        return qfalse;
    }
    (*menu).window.background = (*sh().DC).registerShaderNoMip.unwrap()(buff);
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_cinematic(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_String_Parse(handle, addr_of_mut!((*menu).window.cinematicName)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_ownerdrawFlag(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int = 0;
    let menu = item as *mut menuDef_t;

    if PC_Int_Parse(handle, &mut i) == 0 {
        return qfalse;
    }
    (*menu).window.ownerDrawFlags |= i;
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_ownerdraw(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_Int_Parse(handle, addr_of_mut!((*menu).window.ownerDraw)) == 0 {
        return qfalse;
    }
    qtrue
}

// decoration
pub unsafe extern "C-unwind" fn MenuParse_popup(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    let menu = item as *mut menuDef_t;
    (*menu).window.flags |= WINDOW_POPUP;
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_outOfBounds(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    let menu = item as *mut menuDef_t;

    (*menu).window.flags |= WINDOW_OOB_CLICK;
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_soundLoop(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_String_Parse(handle, addr_of_mut!((*menu).soundName)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_fadeClamp(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_Float_Parse(handle, addr_of_mut!((*menu).fadeClamp)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_fadeAmount(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_Float_Parse(handle, addr_of_mut!((*menu).fadeAmount)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_fadeCycle(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_Int_Parse(handle, addr_of_mut!((*menu).fadeCycle)) == 0 {
        return qfalse;
    }
    qtrue
}

pub unsafe extern "C-unwind" fn MenuParse_itemDef(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if (*menu).itemCount < MAX_MENUITEMS {
        let n = (*menu).itemCount as usize;
        (*menu).items[n] = UI_Alloc(core::mem::size_of::<itemDef_t>() as c_int) as *mut itemDef_t;
        // Found in the C: UI_Alloc returns NULL when the pool is full, and
        // the C then clears a NULL item in Item_Init.
        if (*menu).items[n].is_null() {
            return qfalse;
        }
        Item_Init((*menu).items[n]);
        if Item_Parse(handle, (*menu).items[n]) == 0 {
            return qfalse;
        }
        Item_InitControls((*menu).items[n]);
        (*menu).itemCount += 1;
        (*(*menu).items[n]).parent = menu as *mut c_void;
    }
    qtrue
}

/// the C's menuParseKeywords
static MENU_PARSE_KEYWORDS: [(&CStr, KeywordFn); 28] = [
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
pub unsafe extern "C-unwind" fn Menu_Parse(handle: c_int, menu: *mut menuDef_t) -> qboolean {
    let mut token: pc_token_t = core::mem::zeroed();

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] != b'{' as c_char {
        return qfalse;
    }

    loop {
        memset(addr_of_mut!(token) as *mut c_void, 0, core::mem::size_of::<pc_token_t>());
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            pc_source_error!(handle, c!("end of file inside menu\n"));
            return qfalse;
        }

        if token.string[0] == b'}' as c_char {
            return qtrue;
        }

        let Some(func) = keyword_find(&MENU_PARSE_KEYWORDS, token.string.as_ptr()) else {
            pc_source_error!(handle, c!("unknown menu keyword %s"), token.string.as_ptr());
            continue;
        };
        if func(menu as *mut itemDef_t, handle) == 0 {
            pc_source_error!(handle, c!("couldn't parse menu keyword %s"), token.string.as_ptr());
            return qfalse;
        }
    }
    #[allow(unreachable_code)]
    qfalse // bk001205 - LCC missing return value
}

/*
===============
Menu_New
===============
*/
pub unsafe extern "C-unwind" fn Menu_New(handle: c_int) {
    // &Menus[menuCount]: only used when menuCount < MAX_MENUS
    let menu = (addr_of_mut!(sh().Menus) as *mut menuDef_t).wrapping_offset(sh().menuCount as isize);

    if sh().menuCount < MAX_MENUS {
        Menu_Init(menu);
        if Menu_Parse(handle, menu) != 0 {
            Menu_PostParse(menu);
            sh().menuCount += 1;
        }
    }
}

pub unsafe extern "C-unwind" fn Menu_Count() -> c_int {
    sh().menuCount
}

pub unsafe extern "C-unwind" fn Menu_PaintAll() {
    let mut i: c_int;
    if let Some(f) = sh().captureFunc {
        f(sh().captureData);
    }

    i = 0;
    while i < Menu_Count() {
        Menu_Paint(addr_of_mut!(sh().Menus[i as usize]), qfalse);
        i += 1;
    }

    if sh().debugMode != 0 {
        let mut v: vec4_t = [1.0, 1.0, 1.0, 1.0];
        (*sh().DC).drawText.unwrap()(5.0, 25.0, 0.5, v.as_mut_ptr(), va!(c!("fps: %f"), (*sh().DC).FPS as f64), 0.0, 0, 0);
    }
}

pub unsafe extern "C-unwind" fn Menu_Reset() {
    sh().menuCount = 0;
}

#[allow(dead_code)] // the missionpack cgame's; the ui (q3ui-mp) does not call it
pub unsafe extern "C-unwind" fn Display_CaptureItem(x: c_int, y: c_int) -> *mut c_void {
    let mut i: c_int;

    i = 0;
    while i < sh().menuCount {
        // turn off focus each item
        // menu->items[i].window.flags &= ~WINDOW_HASFOCUS;
        if Rect_ContainsPoint(addr_of_mut!(sh().Menus[i as usize].window.rect), x as f32, y as f32) != 0 {
            return addr_of_mut!(sh().Menus[i as usize]) as *mut c_void;
        }
        i += 1;
    }
    null_mut()
}

// FIXME:
pub unsafe extern "C-unwind" fn Display_MouseMove(p: *mut c_void, x: c_int, y: c_int) -> qboolean {
    let mut i: c_int;
    let mut menu = p as *mut menuDef_t;

    if menu.is_null() {
        menu = Menu_GetFocused();
        if !menu.is_null() {
            if (*menu).window.flags & WINDOW_POPUP != 0 {
                Menu_HandleMouseMove(menu, x as f32, y as f32);
                return qtrue;
            }
        }
        i = 0;
        while i < sh().menuCount {
            Menu_HandleMouseMove(addr_of_mut!(sh().Menus[i as usize]), x as f32, y as f32);
            i += 1;
        }
    } else {
        (*menu).window.rect.x += x as f32;
        (*menu).window.rect.y += y as f32;
        Menu_UpdatePosition(menu);
    }
    qtrue
}

#[allow(dead_code)] // the missionpack cgame's; the ui (q3ui-mp) does not call it
pub unsafe extern "C-unwind" fn Display_CursorType(x: c_int, y: c_int) -> c_int {
    let mut i: c_int;
    i = 0;
    while i < sh().menuCount {
        let mut r2: rectDef_t = core::mem::zeroed();
        r2.x = sh().Menus[i as usize].window.rect.x - 3.0;
        r2.y = sh().Menus[i as usize].window.rect.y - 3.0;
        r2.h = 7.0;
        r2.w = r2.h;
        if Rect_ContainsPoint(&mut r2, x as f32, y as f32) != 0 {
            return CURSOR_SIZER;
        }
        i += 1;
    }
    CURSOR_ARROW
}

#[allow(dead_code)] // the missionpack cgame's; the ui (q3ui-mp) does not call it
pub unsafe extern "C-unwind" fn Display_HandleKey(key: c_int, down: qboolean, x: c_int, y: c_int) {
    let mut menu = Display_CaptureItem(x, y) as *mut menuDef_t;
    if menu.is_null() {
        menu = Menu_GetFocused();
    }
    if !menu.is_null() {
        Menu_HandleKey(menu, key, down);
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
unsafe fn Window_CacheContents(window: *mut windowDef_t) {
    if !window.is_null() {
        if !(*window).cinematicName.is_null() {
            let cin = (*sh().DC).playCinematic.unwrap()((*window).cinematicName, 0.0, 0.0, 0.0, 0.0);
            (*sh().DC).stopCinematic.unwrap()(cin);
        }
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
unsafe fn Item_CacheContents(item: *mut itemDef_t) {
    if !item.is_null() {
        Window_CacheContents(addr_of_mut!((*item).window));
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
unsafe fn Menu_CacheContents(menu: *mut menuDef_t) {
    if !menu.is_null() {
        let mut i: c_int;
        Window_CacheContents(addr_of_mut!((*menu).window));
        i = 0;
        while i < (*menu).itemCount {
            Item_CacheContents((*menu).items[i as usize]);
            i += 1;
        }

        if !(*menu).soundName.is_null() && *(*menu).soundName != 0 {
            (*sh().DC).registerSound.unwrap()((*menu).soundName, qfalse);
        }
    }
}

#[allow(dead_code)] // the ui's (q3ui-mp); the missionpack cgame does not call it
pub unsafe extern "C-unwind" fn Display_CacheAll() {
    let mut i: c_int;
    i = 0;
    while i < sh().menuCount {
        Menu_CacheContents(addr_of_mut!(sh().Menus[i as usize]));
        i += 1;
    }
}

unsafe fn Menu_OverActiveItem(menu: *mut menuDef_t, x: f32, y: f32) -> qboolean {
    if !menu.is_null() && (*menu).window.flags & (WINDOW_VISIBLE | WINDOW_FORCED) != 0 {
        if Rect_ContainsPoint(addr_of_mut!((*menu).window.rect), x, y) != 0 {
            let mut i: c_int;
            i = 0;
            while i < (*menu).itemCount {
                let it = (*menu).items[i as usize];
                i += 1;
                // turn off focus each item
                // menu->items[i].window.flags &= ~WINDOW_HASFOCUS;

                if (*it).window.flags & (WINDOW_VISIBLE | WINDOW_FORCED) == 0 {
                    continue;
                }

                if (*it).window.flags & WINDOW_DECORATION != 0 {
                    continue;
                }

                if Rect_ContainsPoint(addr_of_mut!((*it).window.rect), x, y) != 0 {
                    let overItem = it;
                    if (*overItem).type_ == ITEM_TYPE_TEXT && !(*overItem).text.is_null() {
                        if Rect_ContainsPoint(Item_CorrectedTextRect(overItem), x, y) != 0 {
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
