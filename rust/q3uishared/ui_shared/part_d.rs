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

const KEYWORDHASH_SIZE: c_int = 512;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct keywordHash_s {
    pub keyword: *mut c_char,
    pub func: Option<unsafe extern "C" fn(item: *mut itemDef_t, handle: c_int) -> qboolean>,
    pub next: *mut keywordHash_s,
}
pub type keywordHash_t = keywordHash_s;

#[no_mangle]
pub unsafe extern "C" fn KeywordHash_Key(keyword: *mut c_char) -> c_int {
    let mut hash: c_int;
    let mut i: c_int;

    hash = 0;
    i = 0;
    while *keyword.offset(i as isize) != 0 {
        let k = *keyword.offset(i as isize) as c_int;
        if k >= b'A' as c_int && k <= b'Z' as c_int {
            hash = hash.wrapping_add((k + (b'a' as c_int - b'A' as c_int)).wrapping_mul(119i32.wrapping_add(i)));
        } else {
            hash = hash.wrapping_add(k.wrapping_mul(119i32.wrapping_add(i)));
        }
        i = i.wrapping_add(1);
    }
    hash = (hash ^ (hash >> 10) ^ (hash >> 20)) & (KEYWORDHASH_SIZE - 1);
    hash
}

#[no_mangle]
pub unsafe extern "C" fn KeywordHash_Add(table: *mut *mut keywordHash_t, key: *mut keywordHash_t) {
    let hash: c_int;

    hash = KeywordHash_Key((*key).keyword);
    /*
    	if (table[hash]) {
    		int collision = qtrue;
    	}
    */
    (*key).next = *table.offset(hash as isize);
    *table.offset(hash as isize) = key;
}

#[no_mangle]
pub unsafe extern "C" fn KeywordHash_Find(table: *mut *mut keywordHash_t, keyword: *mut c_char) -> *mut keywordHash_t {
    let mut key: *mut keywordHash_t;
    let hash: c_int;

    hash = KeywordHash_Key(keyword);
    key = *table.offset(hash as isize);
    while !key.is_null() {
        if Q_stricmp((*key).keyword, keyword) == 0 {
            return key;
        }
        key = (*key).next;
    }
    null_mut()
}

// Not in the C: whether `size` bytes at `p` can be written as the C writes
// them. A pointer into memoryPool must keep the write inside the pool (the
// C runs past its end); any other pointer is taken as it is.
unsafe fn typeData_write_ok(p: *const c_void, size: usize) -> bool {
    let start = addr_of!(memoryPool) as usize;
    let end = start + MEM_POOL_SIZE as usize;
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
#[no_mangle]
pub unsafe extern "C" fn ItemParse_name(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_String_Parse(handle, addr_of_mut!((*item).window.name)) == 0 {
        return qfalse;
    }
    qtrue
}

// name <string>
#[no_mangle]
pub unsafe extern "C" fn ItemParse_focusSound(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut temp: *const c_char = null();
    if PC_String_Parse(handle, &mut temp) == 0 {
        return qfalse;
    }
    (*item).focusSound = (*DC).registerSound.unwrap()(temp, qfalse);
    qtrue
}

// text <string>
#[no_mangle]
pub unsafe extern "C" fn ItemParse_text(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_String_Parse(handle, addr_of_mut!((*item).text)) == 0 {
        return qfalse;
    }
    qtrue
}

// group <string>
#[no_mangle]
pub unsafe extern "C" fn ItemParse_group(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_String_Parse(handle, addr_of_mut!((*item).window.group)) == 0 {
        return qfalse;
    }
    qtrue
}

// asset_model <string>
#[no_mangle]
pub unsafe extern "C" fn ItemParse_asset_model(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
    (*item).asset = (*DC).registerModel.unwrap()(temp);
    (*modelPtr).angle = rand() % 360;
    qtrue
}

// asset_shader <string>
#[no_mangle]
pub unsafe extern "C" fn ItemParse_asset_shader(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut temp: *const c_char = null();

    if PC_String_Parse(handle, &mut temp) == 0 {
        return qfalse;
    }
    (*item).asset = (*DC).registerShaderNoMip.unwrap()(temp);
    qtrue
}

// model_origin <number> <number> <number>
#[no_mangle]
pub unsafe extern "C" fn ItemParse_model_origin(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn ItemParse_model_fovx(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn ItemParse_model_fovy(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn ItemParse_model_rotation(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn ItemParse_model_angle(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn ItemParse_rect(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Rect_Parse(handle, addr_of_mut!((*item).window.rectClient)) == 0 {
        return qfalse;
    }
    qtrue
}

// style <integer>
#[no_mangle]
pub unsafe extern "C" fn ItemParse_style(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).window.style)) == 0 {
        return qfalse;
    }
    qtrue
}

// decoration
#[no_mangle]
pub unsafe extern "C" fn ItemParse_decoration(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    (*item).window.flags |= WINDOW_DECORATION;
    qtrue
}

// notselectable
#[no_mangle]
pub unsafe extern "C" fn ItemParse_notselectable(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn ItemParse_wrapped(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    (*item).window.flags |= WINDOW_WRAPPED;
    qtrue
}

// auto wrapped
#[no_mangle]
pub unsafe extern "C" fn ItemParse_autowrapped(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    (*item).window.flags |= WINDOW_AUTOWRAPPED;
    qtrue
}

// horizontalscroll
#[no_mangle]
pub unsafe extern "C" fn ItemParse_horizontalscroll(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    (*item).window.flags |= WINDOW_HORIZONTAL;
    qtrue
}

// type <integer>
#[no_mangle]
pub unsafe extern "C" fn ItemParse_type(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).type_)) == 0 {
        return qfalse;
    }
    Item_ValidateTypeData(item);
    qtrue
}

// elementwidth, used for listbox image elements
// uses textalignx for storage
#[no_mangle]
pub unsafe extern "C" fn ItemParse_elementwidth(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn ItemParse_elementheight(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn ItemParse_feeder(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).special)) == 0 {
        return qfalse;
    }
    qtrue
}

// elementtype, used to specify what type of elements a listbox contains
// uses textstyle for storage
#[no_mangle]
pub unsafe extern "C" fn ItemParse_elementtype(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
#[no_mangle]
pub unsafe extern "C" fn ItemParse_columns(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_border(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).window.border)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_bordersize(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).window.borderSize)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_visible(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int = 0;

    if PC_Int_Parse(handle, &mut i) == 0 {
        return qfalse;
    }
    if i != 0 {
        (*item).window.flags |= WINDOW_VISIBLE;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_ownerdraw(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).window.ownerDraw)) == 0 {
        return qfalse;
    }
    (*item).type_ = ITEM_TYPE_OWNERDRAW;
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_align(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).alignment)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_textalign(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).textalignment)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_textalignx(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).textalignx)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_textaligny(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).textaligny)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_textscale(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).textscale)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_textstyle(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Int_Parse(handle, addr_of_mut!((*item).textStyle)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_backcolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_forecolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_bordercolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_outlinecolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Color_Parse(handle, addr_of_mut!((*item).window.outlineColor)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_background(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut temp: *const c_char = null();

    if PC_String_Parse(handle, &mut temp) == 0 {
        return qfalse;
    }
    (*item).window.background = (*DC).registerShaderNoMip.unwrap()(temp);
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_cinematic(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_String_Parse(handle, addr_of_mut!((*item).window.cinematicName)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_doubleClick(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_onFocus(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).onFocus)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_leaveFocus(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).leaveFocus)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_mouseEnter(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).mouseEnter)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_mouseExit(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).mouseExit)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_mouseEnterText(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).mouseEnterText)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_mouseExitText(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).mouseExitText)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_action(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).action)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_special(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Float_Parse(handle, addr_of_mut!((*item).special)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_cvarTest(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_String_Parse(handle, addr_of_mut!((*item).cvarTest)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_cvar(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_maxChars(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_maxPaintChars(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_cvarFloat(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_cvarStrList(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
            PC_SourceError(handle, c!("end of file inside menu item\n"));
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_cvarFloatList(item: *mut itemDef_t, handle: c_int) -> qboolean {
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
            PC_SourceError(handle, c!("end of file inside menu item\n"));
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_addColorRange(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn ItemParse_ownerdrawFlag(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int = 0;
    if PC_Int_Parse(handle, &mut i) == 0 {
        return qfalse;
    }
    (*item).window.ownerDrawFlags |= i;
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_enableCvar(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).enableCvar)) != 0 {
        (*item).cvarFlags = CVAR_ENABLE;
        return qtrue;
    }
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_disableCvar(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).enableCvar)) != 0 {
        (*item).cvarFlags = CVAR_DISABLE;
        return qtrue;
    }
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_showCvar(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).enableCvar)) != 0 {
        (*item).cvarFlags = CVAR_SHOW;
        return qtrue;
    }
    qfalse
}

#[no_mangle]
pub unsafe extern "C" fn ItemParse_hideCvar(item: *mut itemDef_t, handle: c_int) -> qboolean {
    if PC_Script_Parse(handle, addr_of_mut!((*item).enableCvar)) != 0 {
        (*item).cvarFlags = CVAR_HIDE;
        return qtrue;
    }
    qfalse
}

// Not in the C: builds one `{"keyword", func, NULL}` table entry.
const fn keywordHash_entry(
    keyword: *const c_char,
    func: unsafe extern "C" fn(item: *mut itemDef_t, handle: c_int) -> qboolean,
) -> keywordHash_t {
    keywordHash_t { keyword: keyword as *mut c_char, func: Some(func), next: null_mut() }
}

#[no_mangle]
pub static mut itemParseKeywords: [keywordHash_t; 63] = [
    keywordHash_entry(c!("name"), ItemParse_name),
    keywordHash_entry(c!("text"), ItemParse_text),
    keywordHash_entry(c!("group"), ItemParse_group),
    keywordHash_entry(c!("asset_model"), ItemParse_asset_model),
    keywordHash_entry(c!("asset_shader"), ItemParse_asset_shader),
    keywordHash_entry(c!("model_origin"), ItemParse_model_origin),
    keywordHash_entry(c!("model_fovx"), ItemParse_model_fovx),
    keywordHash_entry(c!("model_fovy"), ItemParse_model_fovy),
    keywordHash_entry(c!("model_rotation"), ItemParse_model_rotation),
    keywordHash_entry(c!("model_angle"), ItemParse_model_angle),
    keywordHash_entry(c!("rect"), ItemParse_rect),
    keywordHash_entry(c!("style"), ItemParse_style),
    keywordHash_entry(c!("decoration"), ItemParse_decoration),
    keywordHash_entry(c!("notselectable"), ItemParse_notselectable),
    keywordHash_entry(c!("wrapped"), ItemParse_wrapped),
    keywordHash_entry(c!("autowrapped"), ItemParse_autowrapped),
    keywordHash_entry(c!("horizontalscroll"), ItemParse_horizontalscroll),
    keywordHash_entry(c!("type"), ItemParse_type),
    keywordHash_entry(c!("elementwidth"), ItemParse_elementwidth),
    keywordHash_entry(c!("elementheight"), ItemParse_elementheight),
    keywordHash_entry(c!("feeder"), ItemParse_feeder),
    keywordHash_entry(c!("elementtype"), ItemParse_elementtype),
    keywordHash_entry(c!("columns"), ItemParse_columns),
    keywordHash_entry(c!("border"), ItemParse_border),
    keywordHash_entry(c!("bordersize"), ItemParse_bordersize),
    keywordHash_entry(c!("visible"), ItemParse_visible),
    keywordHash_entry(c!("ownerdraw"), ItemParse_ownerdraw),
    keywordHash_entry(c!("align"), ItemParse_align),
    keywordHash_entry(c!("textalign"), ItemParse_textalign),
    keywordHash_entry(c!("textalignx"), ItemParse_textalignx),
    keywordHash_entry(c!("textaligny"), ItemParse_textaligny),
    keywordHash_entry(c!("textscale"), ItemParse_textscale),
    keywordHash_entry(c!("textstyle"), ItemParse_textstyle),
    keywordHash_entry(c!("backcolor"), ItemParse_backcolor),
    keywordHash_entry(c!("forecolor"), ItemParse_forecolor),
    keywordHash_entry(c!("bordercolor"), ItemParse_bordercolor),
    keywordHash_entry(c!("outlinecolor"), ItemParse_outlinecolor),
    keywordHash_entry(c!("background"), ItemParse_background),
    keywordHash_entry(c!("onFocus"), ItemParse_onFocus),
    keywordHash_entry(c!("leaveFocus"), ItemParse_leaveFocus),
    keywordHash_entry(c!("mouseEnter"), ItemParse_mouseEnter),
    keywordHash_entry(c!("mouseExit"), ItemParse_mouseExit),
    keywordHash_entry(c!("mouseEnterText"), ItemParse_mouseEnterText),
    keywordHash_entry(c!("mouseExitText"), ItemParse_mouseExitText),
    keywordHash_entry(c!("action"), ItemParse_action),
    keywordHash_entry(c!("special"), ItemParse_special),
    keywordHash_entry(c!("cvar"), ItemParse_cvar),
    keywordHash_entry(c!("maxChars"), ItemParse_maxChars),
    keywordHash_entry(c!("maxPaintChars"), ItemParse_maxPaintChars),
    keywordHash_entry(c!("focusSound"), ItemParse_focusSound),
    keywordHash_entry(c!("cvarFloat"), ItemParse_cvarFloat),
    keywordHash_entry(c!("cvarStrList"), ItemParse_cvarStrList),
    keywordHash_entry(c!("cvarFloatList"), ItemParse_cvarFloatList),
    keywordHash_entry(c!("addColorRange"), ItemParse_addColorRange),
    keywordHash_entry(c!("ownerdrawFlag"), ItemParse_ownerdrawFlag),
    keywordHash_entry(c!("enableCvar"), ItemParse_enableCvar),
    keywordHash_entry(c!("cvarTest"), ItemParse_cvarTest),
    keywordHash_entry(c!("disableCvar"), ItemParse_disableCvar),
    keywordHash_entry(c!("showCvar"), ItemParse_showCvar),
    keywordHash_entry(c!("hideCvar"), ItemParse_hideCvar),
    keywordHash_entry(c!("cinematic"), ItemParse_cinematic),
    keywordHash_entry(c!("doubleclick"), ItemParse_doubleClick),
    keywordHash_t { keyword: null_mut(), func: None, next: null_mut() },
];

#[no_mangle]
pub static mut itemParseKeywordHash: [*mut keywordHash_t; KEYWORDHASH_SIZE as usize] =
    [null_mut(); KEYWORDHASH_SIZE as usize];

/*
===============
Item_SetupKeywordHash
===============
*/
#[no_mangle]
pub unsafe extern "C" fn Item_SetupKeywordHash() {
    let mut i: usize;
    let keywords = addr_of_mut!(itemParseKeywords) as *mut keywordHash_t;

    memset(
        addr_of_mut!(itemParseKeywordHash) as *mut c_void,
        0,
        core::mem::size_of::<[*mut keywordHash_t; KEYWORDHASH_SIZE as usize]>(),
    );
    i = 0;
    while !(*keywords.add(i)).keyword.is_null() {
        KeywordHash_Add(addr_of_mut!(itemParseKeywordHash) as *mut *mut keywordHash_t, keywords.add(i));
        i += 1;
    }
}

/*
===============
Item_Parse
===============
*/
#[no_mangle]
pub unsafe extern "C" fn Item_Parse(handle: c_int, item: *mut itemDef_t) -> qboolean {
    let mut token: pc_token_t = core::mem::zeroed();
    let mut key: *mut keywordHash_t;

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] != b'{' as c_char {
        return qfalse;
    }
    loop {
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            PC_SourceError(handle, c!("end of file inside menu item\n"));
            return qfalse;
        }

        if token.string[0] == b'}' as c_char {
            return qtrue;
        }

        key = KeywordHash_Find(addr_of_mut!(itemParseKeywordHash) as *mut *mut keywordHash_t, token.string.as_mut_ptr());
        if key.is_null() {
            PC_SourceError(handle, c!("unknown menu item keyword %s"), token.string.as_ptr());
            continue;
        }
        if (*key).func.unwrap()(item, handle) == 0 {
            PC_SourceError(handle, c!("couldn't parse menu item keyword %s"), token.string.as_ptr());
            return qfalse;
        }
    }
    #[allow(unreachable_code)]
    qfalse // bk001205 - LCC missing return value
}

// Item_InitControls
// init's special control types
#[no_mangle]
pub unsafe extern "C" fn Item_InitControls(item: *mut itemDef_t) {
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

#[no_mangle]
pub unsafe extern "C" fn MenuParse_font(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_String_Parse(handle, addr_of_mut!((*menu).font)) == 0 {
        return qfalse;
    }
    if (*DC).Assets.fontRegistered == 0 {
        (*DC).registerFont.unwrap()((*menu).font, 48, addr_of_mut!((*DC).Assets.textFont));
        (*DC).Assets.fontRegistered = qtrue;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_name(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn MenuParse_fullscreen(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Int_Parse(handle, addr_of_mut!((*menu).fullScreen) as *mut c_int) == 0 {
        // bk001206 - cast qboolean
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_rect(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Rect_Parse(handle, addr_of_mut!((*menu).window.rect)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_style(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Int_Parse(handle, addr_of_mut!((*menu).window.style)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_visible(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn MenuParse_onOpen(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Script_Parse(handle, addr_of_mut!((*menu).onOpen)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_onClose(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Script_Parse(handle, addr_of_mut!((*menu).onClose)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_onESC(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Script_Parse(handle, addr_of_mut!((*menu).onESC)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_border(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Int_Parse(handle, addr_of_mut!((*menu).window.border)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_borderSize(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Float_Parse(handle, addr_of_mut!((*menu).window.borderSize)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_backcolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn MenuParse_forecolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn MenuParse_bordercolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn MenuParse_focuscolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn MenuParse_disablecolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub unsafe extern "C" fn MenuParse_outlinecolor(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;
    if PC_Color_Parse(handle, addr_of_mut!((*menu).window.outlineColor)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_background(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut buff: *const c_char = null();
    let menu = item as *mut menuDef_t;

    if PC_String_Parse(handle, &mut buff) == 0 {
        return qfalse;
    }
    (*menu).window.background = (*DC).registerShaderNoMip.unwrap()(buff);
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_cinematic(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_String_Parse(handle, addr_of_mut!((*menu).window.cinematicName)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_ownerdrawFlag(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let mut i: c_int = 0;
    let menu = item as *mut menuDef_t;

    if PC_Int_Parse(handle, &mut i) == 0 {
        return qfalse;
    }
    (*menu).window.ownerDrawFlags |= i;
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_ownerdraw(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_Int_Parse(handle, addr_of_mut!((*menu).window.ownerDraw)) == 0 {
        return qfalse;
    }
    qtrue
}

// decoration
#[no_mangle]
pub unsafe extern "C" fn MenuParse_popup(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    let menu = item as *mut menuDef_t;
    (*menu).window.flags |= WINDOW_POPUP;
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_outOfBounds(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let _ = handle;
    let menu = item as *mut menuDef_t;

    (*menu).window.flags |= WINDOW_OOB_CLICK;
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_soundLoop(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_String_Parse(handle, addr_of_mut!((*menu).soundName)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_fadeClamp(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_Float_Parse(handle, addr_of_mut!((*menu).fadeClamp)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_fadeAmount(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_Float_Parse(handle, addr_of_mut!((*menu).fadeAmount)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_fadeCycle(item: *mut itemDef_t, handle: c_int) -> qboolean {
    let menu = item as *mut menuDef_t;

    if PC_Int_Parse(handle, addr_of_mut!((*menu).fadeCycle)) == 0 {
        return qfalse;
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn MenuParse_itemDef(item: *mut itemDef_t, handle: c_int) -> qboolean {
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

#[no_mangle]
pub static mut menuParseKeywords: [keywordHash_t; 29] = [
    keywordHash_entry(c!("font"), MenuParse_font),
    keywordHash_entry(c!("name"), MenuParse_name),
    keywordHash_entry(c!("fullscreen"), MenuParse_fullscreen),
    keywordHash_entry(c!("rect"), MenuParse_rect),
    keywordHash_entry(c!("style"), MenuParse_style),
    keywordHash_entry(c!("visible"), MenuParse_visible),
    keywordHash_entry(c!("onOpen"), MenuParse_onOpen),
    keywordHash_entry(c!("onClose"), MenuParse_onClose),
    keywordHash_entry(c!("onESC"), MenuParse_onESC),
    keywordHash_entry(c!("border"), MenuParse_border),
    keywordHash_entry(c!("borderSize"), MenuParse_borderSize),
    keywordHash_entry(c!("backcolor"), MenuParse_backcolor),
    keywordHash_entry(c!("forecolor"), MenuParse_forecolor),
    keywordHash_entry(c!("bordercolor"), MenuParse_bordercolor),
    keywordHash_entry(c!("focuscolor"), MenuParse_focuscolor),
    keywordHash_entry(c!("disablecolor"), MenuParse_disablecolor),
    keywordHash_entry(c!("outlinecolor"), MenuParse_outlinecolor),
    keywordHash_entry(c!("background"), MenuParse_background),
    keywordHash_entry(c!("ownerdraw"), MenuParse_ownerdraw),
    keywordHash_entry(c!("ownerdrawFlag"), MenuParse_ownerdrawFlag),
    keywordHash_entry(c!("outOfBoundsClick"), MenuParse_outOfBounds),
    keywordHash_entry(c!("soundLoop"), MenuParse_soundLoop),
    keywordHash_entry(c!("itemDef"), MenuParse_itemDef),
    keywordHash_entry(c!("cinematic"), MenuParse_cinematic),
    keywordHash_entry(c!("popup"), MenuParse_popup),
    keywordHash_entry(c!("fadeClamp"), MenuParse_fadeClamp),
    keywordHash_entry(c!("fadeCycle"), MenuParse_fadeCycle),
    keywordHash_entry(c!("fadeAmount"), MenuParse_fadeAmount),
    keywordHash_t { keyword: null_mut(), func: None, next: null_mut() },
];

#[no_mangle]
pub static mut menuParseKeywordHash: [*mut keywordHash_t; KEYWORDHASH_SIZE as usize] =
    [null_mut(); KEYWORDHASH_SIZE as usize];

/*
===============
Menu_SetupKeywordHash
===============
*/
#[no_mangle]
pub unsafe extern "C" fn Menu_SetupKeywordHash() {
    let mut i: usize;
    let keywords = addr_of_mut!(menuParseKeywords) as *mut keywordHash_t;

    memset(
        addr_of_mut!(menuParseKeywordHash) as *mut c_void,
        0,
        core::mem::size_of::<[*mut keywordHash_t; KEYWORDHASH_SIZE as usize]>(),
    );
    i = 0;
    while !(*keywords.add(i)).keyword.is_null() {
        KeywordHash_Add(addr_of_mut!(menuParseKeywordHash) as *mut *mut keywordHash_t, keywords.add(i));
        i += 1;
    }
}

/*
===============
Menu_Parse
===============
*/
#[no_mangle]
pub unsafe extern "C" fn Menu_Parse(handle: c_int, menu: *mut menuDef_t) -> qboolean {
    let mut token: pc_token_t = core::mem::zeroed();
    let mut key: *mut keywordHash_t;

    if trap_PC_ReadToken(handle, &mut token) == 0 {
        return qfalse;
    }
    if token.string[0] != b'{' as c_char {
        return qfalse;
    }

    loop {
        memset(addr_of_mut!(token) as *mut c_void, 0, core::mem::size_of::<pc_token_t>());
        if trap_PC_ReadToken(handle, &mut token) == 0 {
            PC_SourceError(handle, c!("end of file inside menu\n"));
            return qfalse;
        }

        if token.string[0] == b'}' as c_char {
            return qtrue;
        }

        key = KeywordHash_Find(addr_of_mut!(menuParseKeywordHash) as *mut *mut keywordHash_t, token.string.as_mut_ptr());
        if key.is_null() {
            PC_SourceError(handle, c!("unknown menu keyword %s"), token.string.as_ptr());
            continue;
        }
        if (*key).func.unwrap()(menu as *mut itemDef_t, handle) == 0 {
            PC_SourceError(handle, c!("couldn't parse menu keyword %s"), token.string.as_ptr());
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
#[no_mangle]
pub unsafe extern "C" fn Menu_New(handle: c_int) {
    // &Menus[menuCount]: only used when menuCount < MAX_MENUS
    let menu = (addr_of_mut!(Menus) as *mut menuDef_t).wrapping_offset(menuCount as isize);

    if menuCount < MAX_MENUS {
        Menu_Init(menu);
        if Menu_Parse(handle, menu) != 0 {
            Menu_PostParse(menu);
            menuCount += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Menu_Count() -> c_int {
    menuCount
}

#[no_mangle]
pub unsafe extern "C" fn Menu_PaintAll() {
    let mut i: c_int;
    if let Some(f) = captureFunc {
        f(captureData);
    }

    i = 0;
    while i < Menu_Count() {
        Menu_Paint(addr_of_mut!(Menus[i as usize]), qfalse);
        i += 1;
    }

    if debugMode != 0 {
        let mut v: vec4_t = [1.0, 1.0, 1.0, 1.0];
        (*DC).drawText.unwrap()(5.0, 25.0, 0.5, v.as_mut_ptr(), va(c!("fps: %f"), (*DC).FPS as f64), 0.0, 0, 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn Menu_Reset() {
    menuCount = 0;
}

#[no_mangle]
pub unsafe extern "C" fn Display_GetContext() -> *mut displayContextDef_t {
    DC
}

#[no_mangle]
pub unsafe extern "C" fn Display_CaptureItem(x: c_int, y: c_int) -> *mut c_void {
    let mut i: c_int;

    i = 0;
    while i < menuCount {
        // turn off focus each item
        // menu->items[i].window.flags &= ~WINDOW_HASFOCUS;
        if Rect_ContainsPoint(addr_of_mut!(Menus[i as usize].window.rect), x as f32, y as f32) != 0 {
            return addr_of_mut!(Menus[i as usize]) as *mut c_void;
        }
        i += 1;
    }
    null_mut()
}

// FIXME:
#[no_mangle]
pub unsafe extern "C" fn Display_MouseMove(p: *mut c_void, x: c_int, y: c_int) -> qboolean {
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
        while i < menuCount {
            Menu_HandleMouseMove(addr_of_mut!(Menus[i as usize]), x as f32, y as f32);
            i += 1;
        }
    } else {
        (*menu).window.rect.x += x as f32;
        (*menu).window.rect.y += y as f32;
        Menu_UpdatePosition(menu);
    }
    qtrue
}

#[no_mangle]
pub unsafe extern "C" fn Display_CursorType(x: c_int, y: c_int) -> c_int {
    let mut i: c_int;
    i = 0;
    while i < menuCount {
        let mut r2: rectDef_t = core::mem::zeroed();
        r2.x = Menus[i as usize].window.rect.x - 3.0;
        r2.y = Menus[i as usize].window.rect.y - 3.0;
        r2.h = 7.0;
        r2.w = r2.h;
        if Rect_ContainsPoint(&mut r2, x as f32, y as f32) != 0 {
            return CURSOR_SIZER;
        }
        i += 1;
    }
    CURSOR_ARROW
}

#[no_mangle]
pub unsafe extern "C" fn Display_HandleKey(key: c_int, down: qboolean, x: c_int, y: c_int) {
    let mut menu = Display_CaptureItem(x, y) as *mut menuDef_t;
    if menu.is_null() {
        menu = Menu_GetFocused();
    }
    if !menu.is_null() {
        Menu_HandleKey(menu, key, down);
    }
}

unsafe fn Window_CacheContents(window: *mut windowDef_t) {
    if !window.is_null() {
        if !(*window).cinematicName.is_null() {
            let cin = (*DC).playCinematic.unwrap()((*window).cinematicName, 0.0, 0.0, 0.0, 0.0);
            (*DC).stopCinematic.unwrap()(cin);
        }
    }
}

unsafe fn Item_CacheContents(item: *mut itemDef_t) {
    if !item.is_null() {
        Window_CacheContents(addr_of_mut!((*item).window));
    }
}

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
            (*DC).registerSound.unwrap()((*menu).soundName, qfalse);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Display_CacheAll() {
    let mut i: c_int;
    i = 0;
    while i < menuCount {
        Menu_CacheContents(addr_of_mut!(Menus[i as usize]));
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
