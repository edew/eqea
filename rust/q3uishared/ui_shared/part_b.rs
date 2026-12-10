// ui_shared.c lines 1299-2907: from Item_EnableShowViaCvar to
// Item_Text_AutoWrapped_Paint. Focus, mouse enter/leave, the per-type key
// handlers (list box, yes/no, multi, text field, slider, bind is in part C),
// the scroll capture functions, cursor movement between items, cinematics
// closing, Menu_HandleKey, and the text extents/colour/auto-wrapped text.
//
// Found in the C (undefined behaviour, made defined here):
// - Item_SetFocus: an item with a NULL parent dereferences NULL in the
//   final loop over parent->items; skipped here.
// - Item_Slider_ThumbPosition: editDef NULL with item->cvar NULL reads
//   editDef->minVal through NULL; returns x here (before getCVarValue).
// - Item_TextField_HandleKey: an item->cursorPos past the cvar string's
//   length (or negative) gives memmove a negative (huge size_t) length, and
//   inserting into a 1023-character buffer writes past buff; the move and
//   the write are skipped where they would leave buff.
// - Menu_SetPrevCursorItem / Menu_SetNextCursorItem read menu->items[-1]
//   and menu->items[itemCount] (past the array when itemCount is
//   MAX_MENUITEMS); kept as the C's raw reads with .offset().
// - Menus_Activate and Menu_HandleKey run a script on an itemDef_t on the
//   stack with only parent set; the rest is zeroed here.
// - Item_Text_AutoWrapped_Paint: a run of over 1023 characters without a
//   break overruns buff; the copy stops at the bound here.

// (not in the C) menu->items[i] and &Menus[i] as the C reads them
unsafe fn part_b_menu_item(menu: *mut menuDef_t, i: c_int) -> *mut itemDef_t {
    // menu->items[i] as the C reads it (no bounds check)
    *(addr_of_mut!((*menu).items) as *mut *mut itemDef_t).offset(i as isize)
}

unsafe fn part_b_menus(i: c_int) -> *mut menuDef_t {
    // &Menus[i]
    (addr_of_mut!(sh().Menus) as *mut menuDef_t).offset(i as isize)
}

pub unsafe extern "C-unwind" fn Item_EnableShowViaCvar(item: *mut itemDef_t, flag: c_int) -> qboolean {
    let mut script: [c_char; 1024] = [0; 1024];
    let mut p: *mut c_char;
    if !item.is_null()
        && !(*item).enableCvar.is_null()
        && *(*item).enableCvar != 0
        && !(*item).cvarTest.is_null()
        && *(*item).cvarTest != 0
    {
        let mut buff: [c_char; 1024] = [0; 1024];
        (*sh().DC).getCVarString.unwrap()((*item).cvarTest, buff.as_mut_ptr(), 1024);

        Q_strcat(script.as_mut_ptr(), 1024, (*item).enableCvar);
        p = script.as_mut_ptr();
        loop {
            let mut val: *const c_char = null();
            // expect value then ; or NULL, NULL ends list
            if String_Parse(&mut p, &mut val) == 0 {
                return if (*item).cvarFlags & flag != 0 { qfalse } else { qtrue };
            }

            if *val == b';' as c_char && *val.add(1) == 0 {
                continue;
            }

            // enable it if any of the values are true
            if (*item).cvarFlags & flag != 0 {
                if Q_stricmp(buff.as_ptr(), val) == 0 {
                    return qtrue;
                }
            } else {
                // disable it if any of the values are true
                if Q_stricmp(buff.as_ptr(), val) == 0 {
                    return qfalse;
                }
            }
        }
        // (the C's return after the endless loop is unreachable)
    }
    qtrue
}

// will optionaly set focus to this item
pub unsafe extern "C-unwind" fn Item_SetFocus(item: *mut itemDef_t, x: f32, y: f32) -> qboolean {
    let oldFocus: *mut itemDef_t;
    let mut sfx: *mut sfxHandle_t = addr_of_mut!((*sh().DC).Assets.itemFocusSound);
    let mut playSound: qboolean = qfalse;
    let parent: *mut menuDef_t; // bk001206: = (menuDef_t*)item->parent;
    // sanity check, non-null, not a decoration and does not already have the focus
    if item.is_null()
        || (*item).window.flags & WINDOW_DECORATION != 0
        || (*item).window.flags & WINDOW_HASFOCUS != 0
        || (*item).window.flags & WINDOW_VISIBLE == 0
    {
        return qfalse;
    }

    // bk001206 - this can be NULL.
    parent = (*item).parent as *mut menuDef_t;

    // items can be enabled and disabled based on cvars
    if (*item).cvarFlags & (CVAR_ENABLE | CVAR_DISABLE) != 0 && Item_EnableShowViaCvar(item, CVAR_ENABLE) == 0 {
        return qfalse;
    }

    if (*item).cvarFlags & (CVAR_SHOW | CVAR_HIDE) != 0 && Item_EnableShowViaCvar(item, CVAR_SHOW) == 0 {
        return qfalse;
    }

    oldFocus = Menu_ClearFocus((*item).parent as *mut menuDef_t);

    if (*item).type_ == ITEM_TYPE_TEXT {
        let mut r: rectDef_t = (*item).textRect;
        r.y -= r.h;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            (*item).window.flags |= WINDOW_HASFOCUS;
            if (*item).focusSound != 0 {
                sfx = addr_of_mut!((*item).focusSound);
            }
            playSound = qtrue;
        } else if !oldFocus.is_null() {
            (*oldFocus).window.flags |= WINDOW_HASFOCUS;
            if !(*oldFocus).onFocus.is_null() {
                Item_RunScript(oldFocus, (*oldFocus).onFocus);
            }
        }
    } else {
        (*item).window.flags |= WINDOW_HASFOCUS;
        if !(*item).onFocus.is_null() {
            Item_RunScript(item, (*item).onFocus);
        }
        if (*item).focusSound != 0 {
            sfx = addr_of_mut!((*item).focusSound);
        }
        playSound = qtrue;
    }

    if playSound != 0 && !sfx.is_null() {
        (*sh().DC).startLocalSound.unwrap()(*sfx, CHAN_LOCAL_SOUND as c_int);
    }

    // Found in the C: a NULL parent is dereferenced here; skipped.
    if !parent.is_null() {
        let mut i: c_int = 0;
        while i < (*parent).itemCount {
            if part_b_menu_item(parent, i) == item {
                (*parent).cursorItem = i;
                break;
            }
            i += 1;
        }
    }

    qtrue
}

pub unsafe extern "C-unwind" fn Item_ListBox_MaxScroll(item: *mut itemDef_t) -> c_int {
    let listPtr = (*item).typeData as *mut listBoxDef_t;
    let count: c_int = (*sh().DC).feederCount.unwrap()((*item).special);
    let max: c_int;

    if (*item).window.flags & WINDOW_HORIZONTAL != 0 {
        max = c_ftoi(count as f32 - ((*item).window.rect.w / (*listPtr).elementWidth) + 1.0);
    } else {
        max = c_ftoi(count as f32 - ((*item).window.rect.h / (*listPtr).elementHeight) + 1.0);
    }
    if max < 0 {
        return 0;
    }
    max
}

pub unsafe extern "C-unwind" fn Item_ListBox_ThumbPosition(item: *mut itemDef_t) -> c_int {
    let max: f32;
    let mut pos: f32;
    let size: f32;
    let listPtr = (*item).typeData as *mut listBoxDef_t;

    max = Item_ListBox_MaxScroll(item) as f32;
    if (*item).window.flags & WINDOW_HORIZONTAL != 0 {
        size = ((*item).window.rect.w as f64 - (SCROLLBAR_SIZE * 2.0) - 2.0) as f32;
        if max > 0.0 {
            pos = ((size as f64 - SCROLLBAR_SIZE) / max as f64) as f32;
        } else {
            pos = 0.0;
        }
        pos *= (*listPtr).startPos as f32;
        c_dtoi(((*item).window.rect.x + 1.0) as f64 + SCROLLBAR_SIZE + pos as f64)
    } else {
        size = ((*item).window.rect.h as f64 - (SCROLLBAR_SIZE * 2.0) - 2.0) as f32;
        if max > 0.0 {
            pos = ((size as f64 - SCROLLBAR_SIZE) / max as f64) as f32;
        } else {
            pos = 0.0;
        }
        pos *= (*listPtr).startPos as f32;
        c_dtoi(((*item).window.rect.y + 1.0) as f64 + SCROLLBAR_SIZE + pos as f64)
    }
}

pub unsafe extern "C-unwind" fn Item_ListBox_ThumbDrawPosition(item: *mut itemDef_t) -> c_int {
    let min: c_int;
    let max: c_int;

    if sh().itemCapture == item {
        if (*item).window.flags & WINDOW_HORIZONTAL != 0 {
            min = c_dtoi((*item).window.rect.x as f64 + SCROLLBAR_SIZE + 1.0);
            max = c_dtoi(((*item).window.rect.x + (*item).window.rect.w) as f64 - 2.0 * SCROLLBAR_SIZE - 1.0);
            if (*sh().DC).cursorx as f64 >= min as f64 + SCROLLBAR_SIZE / 2.0
                && (*sh().DC).cursorx as f64 <= max as f64 + SCROLLBAR_SIZE / 2.0
            {
                c_dtoi((*sh().DC).cursorx as f64 - SCROLLBAR_SIZE / 2.0)
            } else {
                Item_ListBox_ThumbPosition(item)
            }
        } else {
            min = c_dtoi((*item).window.rect.y as f64 + SCROLLBAR_SIZE + 1.0);
            max = c_dtoi(((*item).window.rect.y + (*item).window.rect.h) as f64 - 2.0 * SCROLLBAR_SIZE - 1.0);
            if (*sh().DC).cursory as f64 >= min as f64 + SCROLLBAR_SIZE / 2.0
                && (*sh().DC).cursory as f64 <= max as f64 + SCROLLBAR_SIZE / 2.0
            {
                c_dtoi((*sh().DC).cursory as f64 - SCROLLBAR_SIZE / 2.0)
            } else {
                Item_ListBox_ThumbPosition(item)
            }
        }
    } else {
        Item_ListBox_ThumbPosition(item)
    }
}

pub unsafe extern "C-unwind" fn Item_Slider_ThumbPosition(item: *mut itemDef_t) -> f32 {
    let mut value: f32;
    let range: f32;
    let mut x: f32;
    let editDef = (*item).typeData as *mut editFieldDef_t;

    if !(*item).text.is_null() {
        x = (*item).textRect.x + (*item).textRect.w + 8.0;
    } else {
        x = (*item).window.rect.x;
    }

    if editDef.is_null() && !(*item).cvar.is_null() {
        return x;
    }
    if editDef.is_null() {
        // Found in the C: with no cvar either, the C goes on to read
        // editDef->minVal through NULL.
        return x;
    }

    value = (*sh().DC).getCVarValue.unwrap()((*item).cvar);

    if value < (*editDef).minVal {
        value = (*editDef).minVal;
    } else if value > (*editDef).maxVal {
        value = (*editDef).maxVal;
    }

    range = (*editDef).maxVal - (*editDef).minVal;
    value -= (*editDef).minVal;
    value /= range;
    //value /= (editDef->maxVal - editDef->minVal);
    value = (value as f64 * SLIDER_WIDTH) as f32;
    x += value;
    // vm fuckage
    //x = x + (((float)value / editDef->maxVal) * SLIDER_WIDTH);
    x
}

pub unsafe extern "C-unwind" fn Item_Slider_OverSlider(item: *mut itemDef_t, x: f32, y: f32) -> c_int {
    let mut r = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };

    r.x = (Item_Slider_ThumbPosition(item) as f64 - (SLIDER_THUMB_WIDTH / 2.0)) as f32;
    r.y = (*item).window.rect.y - 2.0;
    r.w = SLIDER_THUMB_WIDTH as f32;
    r.h = SLIDER_THUMB_HEIGHT as f32;

    if Rect_ContainsPoint(&mut r, x, y) != 0 {
        return WINDOW_LB_THUMB;
    }
    0
}

pub unsafe extern "C-unwind" fn Item_ListBox_OverLB(item: *mut itemDef_t, x: f32, y: f32) -> c_int {
    let mut r = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    let thumbstart: c_int;

    let _count: c_int = (*sh().DC).feederCount.unwrap()((*item).special);
    let _listPtr = (*item).typeData as *mut listBoxDef_t;
    if (*item).window.flags & WINDOW_HORIZONTAL != 0 {
        // check if on left arrow
        r.x = (*item).window.rect.x;
        r.y = (((*item).window.rect.y + (*item).window.rect.h) as f64 - SCROLLBAR_SIZE) as f32;
        r.w = SCROLLBAR_SIZE as f32;
        r.h = r.w;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            return WINDOW_LB_LEFTARROW;
        }
        // check if on right arrow
        r.x = (((*item).window.rect.x + (*item).window.rect.w) as f64 - SCROLLBAR_SIZE) as f32;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            return WINDOW_LB_RIGHTARROW;
        }
        // check if on thumb
        thumbstart = Item_ListBox_ThumbPosition(item);
        r.x = thumbstart as f32;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            return WINDOW_LB_THUMB;
        }
        r.x = ((*item).window.rect.x as f64 + SCROLLBAR_SIZE) as f32;
        r.w = thumbstart as f32 - r.x;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            return WINDOW_LB_PGUP;
        }
        r.x = (thumbstart as f64 + SCROLLBAR_SIZE) as f32;
        r.w = (((*item).window.rect.x + (*item).window.rect.w) as f64 - SCROLLBAR_SIZE) as f32;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            return WINDOW_LB_PGDN;
        }
    } else {
        r.x = (((*item).window.rect.x + (*item).window.rect.w) as f64 - SCROLLBAR_SIZE) as f32;
        r.y = (*item).window.rect.y;
        r.w = SCROLLBAR_SIZE as f32;
        r.h = r.w;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            return WINDOW_LB_LEFTARROW;
        }
        r.y = (((*item).window.rect.y + (*item).window.rect.h) as f64 - SCROLLBAR_SIZE) as f32;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            return WINDOW_LB_RIGHTARROW;
        }
        thumbstart = Item_ListBox_ThumbPosition(item);
        r.y = thumbstart as f32;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            return WINDOW_LB_THUMB;
        }
        r.y = ((*item).window.rect.y as f64 + SCROLLBAR_SIZE) as f32;
        r.h = thumbstart as f32 - r.y;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            return WINDOW_LB_PGUP;
        }
        r.y = (thumbstart as f64 + SCROLLBAR_SIZE) as f32;
        r.h = (((*item).window.rect.y + (*item).window.rect.h) as f64 - SCROLLBAR_SIZE) as f32;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            return WINDOW_LB_PGDN;
        }
    }
    0
}

pub unsafe extern "C-unwind" fn Item_ListBox_MouseEnter(item: *mut itemDef_t, x: f32, y: f32) {
    let mut r = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    let listPtr = (*item).typeData as *mut listBoxDef_t;

    (*item).window.flags &=
        !(WINDOW_LB_LEFTARROW | WINDOW_LB_RIGHTARROW | WINDOW_LB_THUMB | WINDOW_LB_PGUP | WINDOW_LB_PGDN);
    (*item).window.flags |= Item_ListBox_OverLB(item, x, y);

    if (*item).window.flags & WINDOW_HORIZONTAL != 0 {
        if (*item).window.flags
            & (WINDOW_LB_LEFTARROW | WINDOW_LB_RIGHTARROW | WINDOW_LB_THUMB | WINDOW_LB_PGUP | WINDOW_LB_PGDN)
            == 0
        {
            // check for selection hit as we have exausted buttons and thumb
            if (*listPtr).elementStyle == LISTBOX_IMAGE {
                r.x = (*item).window.rect.x;
                r.y = (*item).window.rect.y;
                r.h = ((*item).window.rect.h as f64 - SCROLLBAR_SIZE) as f32;
                r.w = (*item).window.rect.w - (*listPtr).drawPadding as f32;
                if Rect_ContainsPoint(&mut r, x, y) != 0 {
                    (*listPtr).cursorPos =
                        c_ftoi((x - r.x) / (*listPtr).elementWidth).wrapping_add((*listPtr).startPos);
                    if (*listPtr).cursorPos >= (*listPtr).endPos {
                        (*listPtr).cursorPos = (*listPtr).endPos;
                    }
                }
            } else {
                // text hit..
            }
        }
    } else if (*item).window.flags
        & (WINDOW_LB_LEFTARROW | WINDOW_LB_RIGHTARROW | WINDOW_LB_THUMB | WINDOW_LB_PGUP | WINDOW_LB_PGDN)
        == 0
    {
        r.x = (*item).window.rect.x;
        r.y = (*item).window.rect.y;
        r.w = ((*item).window.rect.w as f64 - SCROLLBAR_SIZE) as f32;
        r.h = (*item).window.rect.h - (*listPtr).drawPadding as f32;
        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            (*listPtr).cursorPos =
                c_ftoi((y - 2.0 - r.y) / (*listPtr).elementHeight).wrapping_add((*listPtr).startPos);
            if (*listPtr).cursorPos > (*listPtr).endPos {
                (*listPtr).cursorPos = (*listPtr).endPos;
            }
        }
    }
}

pub unsafe extern "C-unwind" fn Item_MouseEnter(item: *mut itemDef_t, x: f32, y: f32) {
    if !item.is_null() {
        let mut r: rectDef_t = (*item).textRect;
        r.y -= r.h;
        // in the text rect?

        // items can be enabled and disabled based on cvars
        if (*item).cvarFlags & (CVAR_ENABLE | CVAR_DISABLE) != 0 && Item_EnableShowViaCvar(item, CVAR_ENABLE) == 0 {
            return;
        }

        if (*item).cvarFlags & (CVAR_SHOW | CVAR_HIDE) != 0 && Item_EnableShowViaCvar(item, CVAR_SHOW) == 0 {
            return;
        }

        if Rect_ContainsPoint(&mut r, x, y) != 0 {
            if (*item).window.flags & WINDOW_MOUSEOVERTEXT == 0 {
                Item_RunScript(item, (*item).mouseEnterText);
                (*item).window.flags |= WINDOW_MOUSEOVERTEXT;
            }
            if (*item).window.flags & WINDOW_MOUSEOVER == 0 {
                Item_RunScript(item, (*item).mouseEnter);
                (*item).window.flags |= WINDOW_MOUSEOVER;
            }
        } else {
            // not in the text rect
            if (*item).window.flags & WINDOW_MOUSEOVERTEXT != 0 {
                // if we were
                Item_RunScript(item, (*item).mouseExitText);
                (*item).window.flags &= !WINDOW_MOUSEOVERTEXT;
            }
            if (*item).window.flags & WINDOW_MOUSEOVER == 0 {
                Item_RunScript(item, (*item).mouseEnter);
                (*item).window.flags |= WINDOW_MOUSEOVER;
            }

            if (*item).type_ == ITEM_TYPE_LISTBOX {
                Item_ListBox_MouseEnter(item, x, y);
            }
        }
    }
}

pub unsafe extern "C-unwind" fn Item_MouseLeave(item: *mut itemDef_t) {
    if !item.is_null() {
        if (*item).window.flags & WINDOW_MOUSEOVERTEXT != 0 {
            Item_RunScript(item, (*item).mouseExitText);
            (*item).window.flags &= !WINDOW_MOUSEOVERTEXT;
        }
        Item_RunScript(item, (*item).mouseExit);
        (*item).window.flags &= !(WINDOW_LB_RIGHTARROW | WINDOW_LB_LEFTARROW);
    }
}

pub unsafe extern "C-unwind" fn Item_SetMouseOver(item: *mut itemDef_t, focus: qboolean) {
    if !item.is_null() {
        if focus != 0 {
            (*item).window.flags |= WINDOW_MOUSEOVER;
        } else {
            (*item).window.flags &= !WINDOW_MOUSEOVER;
        }
    }
}

pub unsafe extern "C-unwind" fn Item_OwnerDraw_HandleKey(item: *mut itemDef_t, key: c_int) -> qboolean {
    if !item.is_null() {
        if let Some(ownerDrawHandleKey) = (*sh().DC).ownerDrawHandleKey {
            return ownerDrawHandleKey(
                (*item).window.ownerDraw,
                (*item).window.ownerDrawFlags,
                addr_of_mut!((*item).special),
                key,
            );
        }
    }
    qfalse
}

pub unsafe extern "C-unwind" fn Item_ListBox_HandleKey(
    item: *mut itemDef_t,
    key: c_int,
    _down: qboolean,
    force: qboolean,
) -> qboolean {
    let listPtr = (*item).typeData as *mut listBoxDef_t;
    let count: c_int = (*sh().DC).feederCount.unwrap()((*item).special);
    let max: c_int;
    let viewmax: c_int;

    if force != 0
        || (Rect_ContainsPoint(
            addr_of_mut!((*item).window.rect),
            (*sh().DC).cursorx as f32,
            (*sh().DC).cursory as f32,
        ) != 0
            && (*item).window.flags & WINDOW_HASFOCUS != 0)
    {
        max = Item_ListBox_MaxScroll(item);
        if (*item).window.flags & WINDOW_HORIZONTAL != 0 {
            viewmax = c_ftoi((*item).window.rect.w / (*listPtr).elementWidth);
            if key == K_LEFTARROW as c_int || key == K_KP_LEFTARROW as c_int {
                if (*listPtr).notselectable == 0 {
                    (*listPtr).cursorPos = (*listPtr).cursorPos.wrapping_sub(1);
                    if (*listPtr).cursorPos < 0 {
                        (*listPtr).cursorPos = 0;
                    }
                    if (*listPtr).cursorPos < (*listPtr).startPos {
                        (*listPtr).startPos = (*listPtr).cursorPos;
                    }
                    if (*listPtr).cursorPos >= (*listPtr).startPos.wrapping_add(viewmax) {
                        (*listPtr).startPos = (*listPtr).cursorPos.wrapping_sub(viewmax).wrapping_add(1);
                    }
                    (*item).cursorPos = (*listPtr).cursorPos;
                    (*sh().DC).feederSelection.unwrap()((*item).special, (*item).cursorPos);
                } else {
                    (*listPtr).startPos = (*listPtr).startPos.wrapping_sub(1);
                    if (*listPtr).startPos < 0 {
                        (*listPtr).startPos = 0;
                    }
                }
                return qtrue;
            }
            if key == K_RIGHTARROW as c_int || key == K_KP_RIGHTARROW as c_int {
                if (*listPtr).notselectable == 0 {
                    (*listPtr).cursorPos = (*listPtr).cursorPos.wrapping_add(1);
                    if (*listPtr).cursorPos < (*listPtr).startPos {
                        (*listPtr).startPos = (*listPtr).cursorPos;
                    }
                    if (*listPtr).cursorPos >= count {
                        (*listPtr).cursorPos = count.wrapping_sub(1);
                    }
                    if (*listPtr).cursorPos >= (*listPtr).startPos.wrapping_add(viewmax) {
                        (*listPtr).startPos = (*listPtr).cursorPos.wrapping_sub(viewmax).wrapping_add(1);
                    }
                    (*item).cursorPos = (*listPtr).cursorPos;
                    (*sh().DC).feederSelection.unwrap()((*item).special, (*item).cursorPos);
                } else {
                    (*listPtr).startPos = (*listPtr).startPos.wrapping_add(1);
                    if (*listPtr).startPos >= count {
                        (*listPtr).startPos = count.wrapping_sub(1);
                    }
                }
                return qtrue;
            }
        } else {
            viewmax = c_ftoi((*item).window.rect.h / (*listPtr).elementHeight);
            if key == K_UPARROW as c_int || key == K_KP_UPARROW as c_int {
                if (*listPtr).notselectable == 0 {
                    (*listPtr).cursorPos = (*listPtr).cursorPos.wrapping_sub(1);
                    if (*listPtr).cursorPos < 0 {
                        (*listPtr).cursorPos = 0;
                    }
                    if (*listPtr).cursorPos < (*listPtr).startPos {
                        (*listPtr).startPos = (*listPtr).cursorPos;
                    }
                    if (*listPtr).cursorPos >= (*listPtr).startPos.wrapping_add(viewmax) {
                        (*listPtr).startPos = (*listPtr).cursorPos.wrapping_sub(viewmax).wrapping_add(1);
                    }
                    (*item).cursorPos = (*listPtr).cursorPos;
                    (*sh().DC).feederSelection.unwrap()((*item).special, (*item).cursorPos);
                } else {
                    (*listPtr).startPos = (*listPtr).startPos.wrapping_sub(1);
                    if (*listPtr).startPos < 0 {
                        (*listPtr).startPos = 0;
                    }
                }
                return qtrue;
            }
            if key == K_DOWNARROW as c_int || key == K_KP_DOWNARROW as c_int {
                if (*listPtr).notselectable == 0 {
                    (*listPtr).cursorPos = (*listPtr).cursorPos.wrapping_add(1);
                    if (*listPtr).cursorPos < (*listPtr).startPos {
                        (*listPtr).startPos = (*listPtr).cursorPos;
                    }
                    if (*listPtr).cursorPos >= count {
                        (*listPtr).cursorPos = count.wrapping_sub(1);
                    }
                    if (*listPtr).cursorPos >= (*listPtr).startPos.wrapping_add(viewmax) {
                        (*listPtr).startPos = (*listPtr).cursorPos.wrapping_sub(viewmax).wrapping_add(1);
                    }
                    (*item).cursorPos = (*listPtr).cursorPos;
                    (*sh().DC).feederSelection.unwrap()((*item).special, (*item).cursorPos);
                } else {
                    (*listPtr).startPos = (*listPtr).startPos.wrapping_add(1);
                    if (*listPtr).startPos > max {
                        (*listPtr).startPos = max;
                    }
                }
                return qtrue;
            }
        }
        // mouse hit
        if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int {
            if (*item).window.flags & WINDOW_LB_LEFTARROW != 0 {
                (*listPtr).startPos = (*listPtr).startPos.wrapping_sub(1);
                if (*listPtr).startPos < 0 {
                    (*listPtr).startPos = 0;
                }
            } else if (*item).window.flags & WINDOW_LB_RIGHTARROW != 0 {
                // one down
                (*listPtr).startPos = (*listPtr).startPos.wrapping_add(1);
                if (*listPtr).startPos > max {
                    (*listPtr).startPos = max;
                }
            } else if (*item).window.flags & WINDOW_LB_PGUP != 0 {
                // page up
                (*listPtr).startPos = (*listPtr).startPos.wrapping_sub(viewmax);
                if (*listPtr).startPos < 0 {
                    (*listPtr).startPos = 0;
                }
            } else if (*item).window.flags & WINDOW_LB_PGDN != 0 {
                // page down
                (*listPtr).startPos = (*listPtr).startPos.wrapping_add(viewmax);
                if (*listPtr).startPos > max {
                    (*listPtr).startPos = max;
                }
            } else if (*item).window.flags & WINDOW_LB_THUMB != 0 {
                // Display_SetCaptureItem(item);
            } else {
                // select an item
                if (*sh().DC).realTime < sh().lastListBoxClickTime && !(*listPtr).doubleClick.is_null() {
                    Item_RunScript(item, (*listPtr).doubleClick);
                }
                sh().lastListBoxClickTime = (*sh().DC).realTime.wrapping_add(DOUBLE_CLICK_DELAY);
                if (*item).cursorPos != (*listPtr).cursorPos {
                    (*item).cursorPos = (*listPtr).cursorPos;
                    (*sh().DC).feederSelection.unwrap()((*item).special, (*item).cursorPos);
                }
            }
            return qtrue;
        }
        if key == K_HOME as c_int || key == K_KP_HOME as c_int {
            // home
            (*listPtr).startPos = 0;
            return qtrue;
        }
        if key == K_END as c_int || key == K_KP_END as c_int {
            // end
            (*listPtr).startPos = max;
            return qtrue;
        }
        if key == K_PGUP as c_int || key == K_KP_PGUP as c_int {
            // page up
            if (*listPtr).notselectable == 0 {
                (*listPtr).cursorPos = (*listPtr).cursorPos.wrapping_sub(viewmax);
                if (*listPtr).cursorPos < 0 {
                    (*listPtr).cursorPos = 0;
                }
                if (*listPtr).cursorPos < (*listPtr).startPos {
                    (*listPtr).startPos = (*listPtr).cursorPos;
                }
                if (*listPtr).cursorPos >= (*listPtr).startPos.wrapping_add(viewmax) {
                    (*listPtr).startPos = (*listPtr).cursorPos.wrapping_sub(viewmax).wrapping_add(1);
                }
                (*item).cursorPos = (*listPtr).cursorPos;
                (*sh().DC).feederSelection.unwrap()((*item).special, (*item).cursorPos);
            } else {
                (*listPtr).startPos = (*listPtr).startPos.wrapping_sub(viewmax);
                if (*listPtr).startPos < 0 {
                    (*listPtr).startPos = 0;
                }
            }
            return qtrue;
        }
        if key == K_PGDN as c_int || key == K_KP_PGDN as c_int {
            // page down
            if (*listPtr).notselectable == 0 {
                (*listPtr).cursorPos = (*listPtr).cursorPos.wrapping_add(viewmax);
                if (*listPtr).cursorPos < (*listPtr).startPos {
                    (*listPtr).startPos = (*listPtr).cursorPos;
                }
                if (*listPtr).cursorPos >= count {
                    (*listPtr).cursorPos = count.wrapping_sub(1);
                }
                if (*listPtr).cursorPos >= (*listPtr).startPos.wrapping_add(viewmax) {
                    (*listPtr).startPos = (*listPtr).cursorPos.wrapping_sub(viewmax).wrapping_add(1);
                }
                (*item).cursorPos = (*listPtr).cursorPos;
                (*sh().DC).feederSelection.unwrap()((*item).special, (*item).cursorPos);
            } else {
                (*listPtr).startPos = (*listPtr).startPos.wrapping_add(viewmax);
                if (*listPtr).startPos > max {
                    (*listPtr).startPos = max;
                }
            }
            return qtrue;
        }
    }
    qfalse
}

pub unsafe extern "C-unwind" fn Item_YesNo_HandleKey(item: *mut itemDef_t, key: c_int) -> qboolean {
    if Rect_ContainsPoint(addr_of_mut!((*item).window.rect), (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32) != 0
        && (*item).window.flags & WINDOW_HASFOCUS != 0
        && !(*item).cvar.is_null()
    {
        if key == K_MOUSE1 as c_int || key == K_ENTER as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int {
            (*sh().DC).setCVar.unwrap()(
                (*item).cvar,
                va!(c"%i".as_ptr(), ((*sh().DC).getCVarValue.unwrap()((*item).cvar) == 0.0) as c_int),
            );
            return qtrue;
        }
    }

    qfalse
}

pub unsafe extern "C-unwind" fn Item_Multi_CountSettings(item: *mut itemDef_t) -> c_int {
    let multiPtr = (*item).typeData as *mut multiDef_t;
    if multiPtr.is_null() {
        return 0;
    }
    (*multiPtr).count
}

pub unsafe extern "C-unwind" fn Item_Multi_FindCvarByValue(item: *mut itemDef_t) -> c_int {
    let mut buff: [c_char; 1024] = [0; 1024];
    let mut value: f32 = 0.0;
    let multiPtr = (*item).typeData as *mut multiDef_t;
    if !multiPtr.is_null() {
        if (*multiPtr).strDef != 0 {
            (*sh().DC).getCVarString.unwrap()((*item).cvar, buff.as_mut_ptr(), 1024);
        } else {
            value = (*sh().DC).getCVarValue.unwrap()((*item).cvar);
        }
        let mut i: c_int = 0;
        while i < (*multiPtr).count {
            if (*multiPtr).strDef != 0 {
                let s = *(addr_of_mut!((*multiPtr).cvarStr) as *mut *const c_char).offset(i as isize);
                if Q_stricmp(buff.as_ptr(), s) == 0 {
                    return i;
                }
            } else if *(addr_of_mut!((*multiPtr).cvarValue) as *mut f32).offset(i as isize) == value {
                return i;
            }
            i += 1;
        }
    }
    0
}

pub unsafe extern "C-unwind" fn Item_Multi_Setting(item: *mut itemDef_t) -> *const c_char {
    let mut buff: [c_char; 1024] = [0; 1024];
    let mut value: f32 = 0.0;
    let multiPtr = (*item).typeData as *mut multiDef_t;
    if !multiPtr.is_null() {
        if (*multiPtr).strDef != 0 {
            (*sh().DC).getCVarString.unwrap()((*item).cvar, buff.as_mut_ptr(), 1024);
        } else {
            value = (*sh().DC).getCVarValue.unwrap()((*item).cvar);
        }
        let mut i: c_int = 0;
        while i < (*multiPtr).count {
            if (*multiPtr).strDef != 0 {
                let s = *(addr_of_mut!((*multiPtr).cvarStr) as *mut *const c_char).offset(i as isize);
                if Q_stricmp(buff.as_ptr(), s) == 0 {
                    return *(addr_of_mut!((*multiPtr).cvarList) as *mut *const c_char).offset(i as isize);
                }
            } else if *(addr_of_mut!((*multiPtr).cvarValue) as *mut f32).offset(i as isize) == value {
                return *(addr_of_mut!((*multiPtr).cvarList) as *mut *const c_char).offset(i as isize);
            }
            i += 1;
        }
    }
    c"".as_ptr()
}

pub unsafe extern "C-unwind" fn Item_Multi_HandleKey(item: *mut itemDef_t, key: c_int) -> qboolean {
    let multiPtr = (*item).typeData as *mut multiDef_t;
    if !multiPtr.is_null() {
        if Rect_ContainsPoint(addr_of_mut!((*item).window.rect), (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32) != 0
            && (*item).window.flags & WINDOW_HASFOCUS != 0
            && !(*item).cvar.is_null()
        {
            if key == K_MOUSE1 as c_int || key == K_ENTER as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int {
                let mut current: c_int = Item_Multi_FindCvarByValue(item).wrapping_add(1);
                let max: c_int = Item_Multi_CountSettings(item);
                if current < 0 || current >= max {
                    current = 0;
                }
                if (*multiPtr).strDef != 0 {
                    (*sh().DC).setCVar.unwrap()(
                        (*item).cvar,
                        *(addr_of_mut!((*multiPtr).cvarStr) as *mut *const c_char).offset(current as isize),
                    );
                } else {
                    let value: f32 = *(addr_of_mut!((*multiPtr).cvarValue) as *mut f32).offset(current as isize);
                    if c_ftoi(value) as f32 == value {
                        (*sh().DC).setCVar.unwrap()((*item).cvar, va!(c"%i".as_ptr(), c_ftoi(value)));
                    } else {
                        (*sh().DC).setCVar.unwrap()((*item).cvar, va!(c"%f".as_ptr(), value as f64));
                    }
                }
                return qtrue;
            }
        }
    }
    qfalse
}

pub unsafe extern "C-unwind" fn Item_TextField_HandleKey(item: *mut itemDef_t, mut key: c_int) -> qboolean {
    let mut buff: [c_char; 1024] = [0; 1024];
    let mut len: c_int;
    let mut newItem: *mut itemDef_t;
    let editPtr = (*item).typeData as *mut editFieldDef_t;
    let b = buff.as_mut_ptr();

    if !(*item).cvar.is_null() {
        // (buff is zeroed above: the C's memset)
        (*sh().DC).getCVarString.unwrap()((*item).cvar, b, 1024);
        len = strlen(b) as c_int;
        if (*editPtr).maxChars != 0 && len > (*editPtr).maxChars {
            len = (*editPtr).maxChars;
        }
        if key & K_CHAR_FLAG != 0 {
            key &= !K_CHAR_FLAG;

            if key == (b'h' - b'a' + 1) as c_int {
                // ctrl-h is backspace
                if (*item).cursorPos > 0 {
                    let n = len.wrapping_add(1).wrapping_sub((*item).cursorPos);
                    // Found in the C: a cursorPos past len + 1 makes the
                    // length negative (a huge size_t); the move is skipped.
                    if n >= 0 {
                        std::ptr::copy(
                            b.offset((*item).cursorPos as isize),
                            b.offset((*item).cursorPos as isize - 1),
                            n as usize,
                        );
                    }
                    (*item).cursorPos -= 1;
                    if (*item).cursorPos < (*editPtr).paintOffset {
                        (*editPtr).paintOffset = (*editPtr).paintOffset.wrapping_sub(1);
                    }
                }
                (*sh().DC).setCVar.unwrap()((*item).cvar, b);
                return qtrue;
            }

            //
            // ignore any non printable chars
            //
            if key < 32 || (*item).cvar.is_null() {
                return qtrue;
            }

            if (*item).type_ == ITEM_TYPE_NUMERICFIELD {
                if key < b'0' as c_int || key > b'9' as c_int {
                    return qfalse;
                }
            }

            if (*sh().DC).getOverstrikeMode.unwrap()() == 0 {
                if (len == MAX_EDITFIELD - 1) || ((*editPtr).maxChars != 0 && len >= (*editPtr).maxChars) {
                    return qtrue;
                }
                let n = len.wrapping_add(1).wrapping_sub((*item).cursorPos);
                // Found in the C: a cursorPos past len + 1 (or negative)
                // gives a bad length or start, and a 1023-character cvar
                // moves its NUL past buff; the move is skipped then.
                if n >= 0 && (*item).cursorPos >= 0 && len < 1023 {
                    std::ptr::copy(
                        b.offset((*item).cursorPos as isize),
                        b.offset((*item).cursorPos as isize + 1),
                        n as usize,
                    );
                }
            } else if (*editPtr).maxChars != 0 && (*item).cursorPos >= (*editPtr).maxChars {
                return qtrue;
            }

            // Found in the C: a cursorPos outside buff writes outside it;
            // the write is skipped then.
            if (*item).cursorPos >= 0 && (*item).cursorPos < 1024 {
                buff[(*item).cursorPos as usize] = key as c_char;
            }

            (*sh().DC).setCVar.unwrap()((*item).cvar, buff.as_ptr());

            if (*item).cursorPos < len.wrapping_add(1) {
                (*item).cursorPos += 1;
                if (*editPtr).maxPaintChars != 0 && (*item).cursorPos > (*editPtr).maxPaintChars {
                    (*editPtr).paintOffset = (*editPtr).paintOffset.wrapping_add(1);
                }
            }
        } else {
            if key == K_DEL as c_int || key == K_KP_DEL as c_int {
                if (*item).cursorPos < len {
                    // Found in the C: a negative cursorPos moves from
                    // before buff; the move is skipped then.
                    if (*item).cursorPos >= 0 {
                        std::ptr::copy(
                            b.offset((*item).cursorPos as isize + 1),
                            b.offset((*item).cursorPos as isize),
                            (len - (*item).cursorPos) as usize,
                        );
                    }
                    (*sh().DC).setCVar.unwrap()((*item).cvar, b);
                }
                return qtrue;
            }

            if key == K_RIGHTARROW as c_int || key == K_KP_RIGHTARROW as c_int {
                if (*editPtr).maxPaintChars != 0
                    && (*item).cursorPos >= (*editPtr).maxPaintChars
                    && (*item).cursorPos < len
                {
                    (*item).cursorPos += 1;
                    (*editPtr).paintOffset = (*editPtr).paintOffset.wrapping_add(1);
                    return qtrue;
                }
                if (*item).cursorPos < len {
                    (*item).cursorPos += 1;
                }
                return qtrue;
            }

            if key == K_LEFTARROW as c_int || key == K_KP_LEFTARROW as c_int {
                if (*item).cursorPos > 0 {
                    (*item).cursorPos -= 1;
                }
                if (*item).cursorPos < (*editPtr).paintOffset {
                    (*editPtr).paintOffset = (*editPtr).paintOffset.wrapping_sub(1);
                }
                return qtrue;
            }

            if key == K_HOME as c_int || key == K_KP_HOME as c_int {
                // || ( tolower(key) == 'a' && trap_Key_IsDown( K_CTRL ) ) ) {
                (*item).cursorPos = 0;
                (*editPtr).paintOffset = 0;
                return qtrue;
            }

            if key == K_END as c_int || key == K_KP_END as c_int {
                // ( tolower(key) == 'e' && trap_Key_IsDown( K_CTRL ) ) ) {
                (*item).cursorPos = len;
                if (*item).cursorPos > (*editPtr).maxPaintChars {
                    (*editPtr).paintOffset = len.wrapping_sub((*editPtr).maxPaintChars);
                }
                return qtrue;
            }

            if key == K_INS as c_int || key == K_KP_INS as c_int {
                (*sh().DC).setOverstrikeMode.unwrap()(((*sh().DC).getOverstrikeMode.unwrap()() == 0) as qboolean);
                return qtrue;
            }
        }

        if key == K_TAB as c_int || key == K_DOWNARROW as c_int || key == K_KP_DOWNARROW as c_int {
            newItem = Menu_SetNextCursorItem((*item).parent as *mut menuDef_t);
            if !newItem.is_null()
                && ((*newItem).type_ == ITEM_TYPE_EDITFIELD || (*newItem).type_ == ITEM_TYPE_NUMERICFIELD)
            {
                sh().g_editItem = newItem;
            }
        }

        if key == K_UPARROW as c_int || key == K_KP_UPARROW as c_int {
            newItem = Menu_SetPrevCursorItem((*item).parent as *mut menuDef_t);
            if !newItem.is_null()
                && ((*newItem).type_ == ITEM_TYPE_EDITFIELD || (*newItem).type_ == ITEM_TYPE_NUMERICFIELD)
            {
                sh().g_editItem = newItem;
            }
        }

        if key == K_ENTER as c_int || key == K_KP_ENTER as c_int || key == K_ESCAPE as c_int {
            return qfalse;
        }

        return qtrue;
    }
    qfalse
}

unsafe fn Scroll_ListBox_AutoFunc(p: *mut c_void) {
    let si = p as *mut scrollInfo_t;
    if (*sh().DC).realTime > (*si).nextScrollTime {
        // need to scroll which is done by simulating a click to the item
        // this is done a bit sideways as the autoscroll "knows" that the item is a listbox
        // so it calls it directly
        Item_ListBox_HandleKey((*si).item, (*si).scrollKey, qtrue, qfalse);
        (*si).nextScrollTime = (*sh().DC).realTime.wrapping_add((*si).adjustValue);
    }

    if (*sh().DC).realTime > (*si).nextAdjustTime {
        (*si).nextAdjustTime = (*sh().DC).realTime.wrapping_add(SCROLL_TIME_ADJUST);
        if (*si).adjustValue > SCROLL_TIME_FLOOR {
            (*si).adjustValue = (*si).adjustValue.wrapping_sub(SCROLL_TIME_ADJUSTOFFSET);
        }
    }
}

unsafe fn Scroll_ListBox_ThumbFunc(p: *mut c_void) {
    let si = p as *mut scrollInfo_t;
    let mut r = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    let mut pos: c_int;
    let max: c_int;

    let listPtr = (*(*si).item).typeData as *mut listBoxDef_t;
    let sitem = (*si).item;
    if (*sitem).window.flags & WINDOW_HORIZONTAL != 0 {
        if (*sh().DC).cursorx as f32 == (*si).xStart {
            return;
        }
        r.x = ((*sitem).window.rect.x as f64 + SCROLLBAR_SIZE + 1.0) as f32;
        r.y = (((*sitem).window.rect.y + (*sitem).window.rect.h) as f64 - SCROLLBAR_SIZE - 1.0) as f32;
        r.h = SCROLLBAR_SIZE as f32;
        r.w = ((*sitem).window.rect.w as f64 - (SCROLLBAR_SIZE * 2.0) - 2.0) as f32;
        max = Item_ListBox_MaxScroll(sitem);
        //
        pos = c_dtoi(
            (((*sh().DC).cursorx as f32 - r.x) as f64 - SCROLLBAR_SIZE / 2.0) * max as f64
                / (r.w as f64 - SCROLLBAR_SIZE),
        );
        if pos < 0 {
            pos = 0;
        } else if pos > max {
            pos = max;
        }
        (*listPtr).startPos = pos;
        (*si).xStart = (*sh().DC).cursorx as f32;
    } else if (*sh().DC).cursory as f32 != (*si).yStart {
        r.x = (((*sitem).window.rect.x + (*sitem).window.rect.w) as f64 - SCROLLBAR_SIZE - 1.0) as f32;
        r.y = ((*sitem).window.rect.y as f64 + SCROLLBAR_SIZE + 1.0) as f32;
        r.h = ((*sitem).window.rect.h as f64 - (SCROLLBAR_SIZE * 2.0) - 2.0) as f32;
        r.w = SCROLLBAR_SIZE as f32;
        max = Item_ListBox_MaxScroll(sitem);
        //
        pos = c_dtoi(
            (((*sh().DC).cursory as f32 - r.y) as f64 - SCROLLBAR_SIZE / 2.0) * max as f64
                / (r.h as f64 - SCROLLBAR_SIZE),
        );
        if pos < 0 {
            pos = 0;
        } else if pos > max {
            pos = max;
        }
        (*listPtr).startPos = pos;
        (*si).yStart = (*sh().DC).cursory as f32;
    }

    if (*sh().DC).realTime > (*si).nextScrollTime {
        // need to scroll which is done by simulating a click to the item
        // this is done a bit sideways as the autoscroll "knows" that the item is a listbox
        // so it calls it directly
        Item_ListBox_HandleKey((*si).item, (*si).scrollKey, qtrue, qfalse);
        (*si).nextScrollTime = (*sh().DC).realTime.wrapping_add((*si).adjustValue);
    }

    if (*sh().DC).realTime > (*si).nextAdjustTime {
        (*si).nextAdjustTime = (*sh().DC).realTime.wrapping_add(SCROLL_TIME_ADJUST);
        if (*si).adjustValue > SCROLL_TIME_FLOOR {
            (*si).adjustValue = (*si).adjustValue.wrapping_sub(SCROLL_TIME_ADJUSTOFFSET);
        }
    }
}

unsafe fn Scroll_Slider_ThumbFunc(p: *mut c_void) {
    let x: f32;
    let mut value: f32;
    let mut cursorx: f32;
    let si = p as *mut scrollInfo_t;
    let editDef = (*(*si).item).typeData as *mut editFieldDef_t;

    if !(*(*si).item).text.is_null() {
        x = (*(*si).item).textRect.x + (*(*si).item).textRect.w + 8.0;
    } else {
        x = (*(*si).item).window.rect.x;
    }

    cursorx = (*sh().DC).cursorx as f32;

    if cursorx < x {
        cursorx = x;
    } else if cursorx as f64 > x as f64 + SLIDER_WIDTH {
        cursorx = (x as f64 + SLIDER_WIDTH) as f32;
    }
    value = cursorx - x;
    value = (value as f64 / SLIDER_WIDTH) as f32;
    value *= (*editDef).maxVal - (*editDef).minVal;
    value += (*editDef).minVal;
    (*sh().DC).setCVar.unwrap()((*(*si).item).cvar, va!(c"%f".as_ptr(), value as f64));
}

pub unsafe extern "C-unwind" fn Item_StartCapture(item: *mut itemDef_t, key: c_int) {
    let flags: c_int;
    match (*item).type_ {
        // (edit fields fall through to the list box case, as in the C)
        ITEM_TYPE_EDITFIELD | ITEM_TYPE_NUMERICFIELD | ITEM_TYPE_LISTBOX => {
            flags = Item_ListBox_OverLB(item, (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32);
            if flags & (WINDOW_LB_LEFTARROW | WINDOW_LB_RIGHTARROW) != 0 {
                sh().scrollInfo.nextScrollTime = (*sh().DC).realTime.wrapping_add(SCROLL_TIME_START);
                sh().scrollInfo.nextAdjustTime = (*sh().DC).realTime.wrapping_add(SCROLL_TIME_ADJUST);
                sh().scrollInfo.adjustValue = SCROLL_TIME_START;
                sh().scrollInfo.scrollKey = key;
                sh().scrollInfo.scrollDir = if flags & WINDOW_LB_LEFTARROW != 0 { qtrue } else { qfalse };
                sh().scrollInfo.item = item;
                sh().captureData = addr_of_mut!(sh().scrollInfo) as *mut c_void;
                sh().captureFunc = Some(Scroll_ListBox_AutoFunc);
                sh().itemCapture = item;
            } else if flags & WINDOW_LB_THUMB != 0 {
                sh().scrollInfo.scrollKey = key;
                sh().scrollInfo.item = item;
                sh().scrollInfo.xStart = (*sh().DC).cursorx as f32;
                sh().scrollInfo.yStart = (*sh().DC).cursory as f32;
                sh().captureData = addr_of_mut!(sh().scrollInfo) as *mut c_void;
                sh().captureFunc = Some(Scroll_ListBox_ThumbFunc);
                sh().itemCapture = item;
            }
        }
        ITEM_TYPE_SLIDER => {
            flags = Item_Slider_OverSlider(item, (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32);
            if flags & WINDOW_LB_THUMB != 0 {
                sh().scrollInfo.scrollKey = key;
                sh().scrollInfo.item = item;
                sh().scrollInfo.xStart = (*sh().DC).cursorx as f32;
                sh().scrollInfo.yStart = (*sh().DC).cursory as f32;
                sh().captureData = addr_of_mut!(sh().scrollInfo) as *mut c_void;
                sh().captureFunc = Some(Scroll_Slider_ThumbFunc);
                sh().itemCapture = item;
            }
        }
        _ => {}
    }
}

pub unsafe extern "C-unwind" fn Item_StopCapture(_item: *mut itemDef_t) {}

pub unsafe extern "C-unwind" fn Item_Slider_HandleKey(item: *mut itemDef_t, key: c_int, _down: qboolean) -> qboolean {
    let x: f32;
    let mut value: f32;
    let width: f32;
    let work: f32;

    //DC->Print("slider handle key\n");
    if (*item).window.flags & WINDOW_HASFOCUS != 0
        && !(*item).cvar.is_null()
        && Rect_ContainsPoint(addr_of_mut!((*item).window.rect), (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32) != 0
    {
        if key == K_MOUSE1 as c_int || key == K_ENTER as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int {
            let editDef = (*item).typeData as *mut editFieldDef_t;
            if !editDef.is_null() {
                let mut testRect: rectDef_t;
                width = SLIDER_WIDTH as f32;
                if !(*item).text.is_null() {
                    x = (*item).textRect.x + (*item).textRect.w + 8.0;
                } else {
                    x = (*item).window.rect.x;
                }

                testRect = (*item).window.rect;
                testRect.x = x;
                value = SLIDER_THUMB_WIDTH as f32 / 2.0;
                testRect.x -= value;
                //DC->Print("slider x: %f\n", testRect.x);
                testRect.w = (SLIDER_WIDTH + (SLIDER_THUMB_WIDTH as f32 / 2.0) as f64) as f32;
                //DC->Print("slider w: %f\n", testRect.w);
                if Rect_ContainsPoint(&mut testRect, (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32) != 0 {
                    work = (*sh().DC).cursorx as f32 - x;
                    value = work / width;
                    value *= (*editDef).maxVal - (*editDef).minVal;
                    // vm fuckage
                    // value = (((float)(DC->cursorx - x)/ SLIDER_WIDTH) * (editDef->maxVal - editDef->minVal));
                    value += (*editDef).minVal;
                    (*sh().DC).setCVar.unwrap()((*item).cvar, va!(c"%f".as_ptr(), value as f64));
                    return qtrue;
                }
            }
        }
    }
    (*sh().DC).Print.unwrap()(c"slider handle key exit\n".as_ptr());
    qfalse
}

pub unsafe extern "C-unwind" fn Item_HandleKey(item: *mut itemDef_t, key: c_int, down: qboolean) -> qboolean {
    if !sh().itemCapture.is_null() {
        Item_StopCapture(sh().itemCapture);
        sh().itemCapture = null_mut();
        sh().captureFunc = None;
        sh().captureData = null_mut();
    } else {
        // bk001206 - parentheses
        if down != 0 && (key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int) {
            Item_StartCapture(item, key);
        }
    }

    if down == 0 {
        return qfalse;
    }

    match (*item).type_ {
        ITEM_TYPE_BUTTON => qfalse,
        ITEM_TYPE_RADIOBUTTON => qfalse,
        ITEM_TYPE_CHECKBOX => qfalse,
        ITEM_TYPE_EDITFIELD | ITEM_TYPE_NUMERICFIELD => {
            //return Item_TextField_HandleKey(item, key);
            qfalse
        }
        ITEM_TYPE_COMBO => qfalse,
        ITEM_TYPE_LISTBOX => Item_ListBox_HandleKey(item, key, down, qfalse),
        ITEM_TYPE_YESNO => Item_YesNo_HandleKey(item, key),
        ITEM_TYPE_MULTI => Item_Multi_HandleKey(item, key),
        ITEM_TYPE_OWNERDRAW => Item_OwnerDraw_HandleKey(item, key),
        ITEM_TYPE_BIND => Item_Bind_HandleKey(item, key, down),
        ITEM_TYPE_SLIDER => Item_Slider_HandleKey(item, key, down),
        //case ITEM_TYPE_IMAGE:
        //  Item_Image_Paint(item);
        //  break;
        _ => qfalse,
    }

    //return qfalse;
}

pub unsafe extern "C-unwind" fn Item_Action(item: *mut itemDef_t) {
    if !item.is_null() {
        Item_RunScript(item, (*item).action);
    }
}

pub unsafe extern "C-unwind" fn Menu_SetPrevCursorItem(menu: *mut menuDef_t) -> *mut itemDef_t {
    let mut wrapped: qboolean = qfalse;
    let oldCursor: c_int = (*menu).cursorItem;

    if (*menu).cursorItem < 0 {
        (*menu).cursorItem = (*menu).itemCount.wrapping_sub(1);
        wrapped = qtrue;
    }

    while (*menu).cursorItem > -1 {
        (*menu).cursorItem -= 1;
        if (*menu).cursorItem < 0 && wrapped == 0 {
            wrapped = qtrue;
            (*menu).cursorItem = (*menu).itemCount.wrapping_sub(1);
        }

        // Found in the C: once wrapped this reads menu->items[-1] (the
        // end of disableColor, NULL unless the menu set one); kept as
        // the C's raw read.
        if Item_SetFocus(part_b_menu_item(menu, (*menu).cursorItem), (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32)
            != 0
        {
            let it = part_b_menu_item(menu, (*menu).cursorItem);
            Menu_HandleMouseMove(menu, (*it).window.rect.x + 1.0, (*it).window.rect.y + 1.0);
            return part_b_menu_item(menu, (*menu).cursorItem);
        }
    }
    (*menu).cursorItem = oldCursor;
    null_mut()
}

pub unsafe extern "C-unwind" fn Menu_SetNextCursorItem(menu: *mut menuDef_t) -> *mut itemDef_t {
    let mut wrapped: qboolean = qfalse;
    let oldCursor: c_int = (*menu).cursorItem;

    if (*menu).cursorItem == -1 {
        (*menu).cursorItem = 0;
        wrapped = qtrue;
    }

    while (*menu).cursorItem < (*menu).itemCount {
        (*menu).cursorItem += 1;
        if (*menu).cursorItem >= (*menu).itemCount && wrapped == 0 {
            wrapped = qtrue;
            (*menu).cursorItem = 0;
        }
        // Found in the C: once wrapped this reads menu->items[itemCount]
        // (past the array when itemCount is MAX_MENUITEMS); kept as the
        // C's raw read.
        if Item_SetFocus(part_b_menu_item(menu, (*menu).cursorItem), (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32)
            != 0
        {
            let it = part_b_menu_item(menu, (*menu).cursorItem);
            Menu_HandleMouseMove(menu, (*it).window.rect.x + 1.0, (*it).window.rect.y + 1.0);
            return part_b_menu_item(menu, (*menu).cursorItem);
        }
    }

    (*menu).cursorItem = oldCursor;
    null_mut()
}

unsafe fn Window_CloseCinematic(window: *mut windowDef_t) {
    if (*window).style == WINDOW_STYLE_CINEMATIC && (*window).cinematic >= 0 {
        (*sh().DC).stopCinematic.unwrap()((*window).cinematic);
        (*window).cinematic = -1;
    }
}

unsafe fn Menu_CloseCinematics(menu: *mut menuDef_t) {
    if !menu.is_null() {
        let mut i: c_int;
        Window_CloseCinematic(addr_of_mut!((*menu).window));
        i = 0;
        while i < (*menu).itemCount {
            let it = part_b_menu_item(menu, i);
            Window_CloseCinematic(addr_of_mut!((*it).window));
            if (*it).type_ == ITEM_TYPE_OWNERDRAW {
                (*sh().DC).stopCinematic.unwrap()(0i32.wrapping_sub((*it).window.ownerDraw));
            }
            i += 1;
        }
    }
}

unsafe fn Display_CloseCinematics() {
    let mut i: c_int = 0;
    while i < sh().menuCount {
        Menu_CloseCinematics(part_b_menus(i));
        i += 1;
    }
}

pub unsafe extern "C-unwind" fn Menus_Activate(menu: *mut menuDef_t) {
    (*menu).window.flags |= WINDOW_HASFOCUS | WINDOW_VISIBLE;
    if !(*menu).onOpen.is_null() {
        // Found in the C: only item.parent is set on this stack item; the
        // rest is zeroed here.
        let mut item: itemDef_t = std::mem::zeroed();
        item.parent = menu as *mut c_void;
        Item_RunScript(&mut item, (*menu).onOpen);
    }

    if !(*menu).soundName.is_null() && *(*menu).soundName != 0 {
        //		DC->stopBackgroundTrack();					// you don't want to do this since it will reset s_rawend
        (*sh().DC).startBackgroundTrack.unwrap()((*menu).soundName, (*menu).soundName);
    }

    Display_CloseCinematics();
}

pub unsafe extern "C-unwind" fn Display_VisibleMenuCount() -> c_int {
    let mut i: c_int = 0;
    let mut count: c_int = 0;
    while i < sh().menuCount {
        if (*part_b_menus(i)).window.flags & (WINDOW_FORCED | WINDOW_VISIBLE) != 0 {
            count += 1;
        }
        i += 1;
    }
    count
}

pub unsafe extern "C-unwind" fn Menus_HandleOOBClick(menu: *mut menuDef_t, key: c_int, down: qboolean) {
    if !menu.is_null() {
        let mut i: c_int;
        // basically the behaviour we are looking for is if there are windows in the stack.. see if
        // the cursor is within any of them.. if not close them otherwise activate them and pass the
        // key on.. force a mouse move to activate focus and script stuff
        if down != 0 && (*menu).window.flags & WINDOW_OOB_CLICK != 0 {
            Menu_RunCloseScript(menu);
            (*menu).window.flags &= !(WINDOW_HASFOCUS | WINDOW_VISIBLE);
        }

        i = 0;
        while i < sh().menuCount {
            if Menu_OverActiveItem(part_b_menus(i), (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32) != 0 {
                Menu_RunCloseScript(menu);
                (*menu).window.flags &= !(WINDOW_HASFOCUS | WINDOW_VISIBLE);
                Menus_Activate(part_b_menus(i));
                Menu_HandleMouseMove(part_b_menus(i), (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32);
                Menu_HandleKey(part_b_menus(i), key, down);
            }
            i += 1;
        }

        if Display_VisibleMenuCount() == 0 {
            if let Some(Pause) = (*sh().DC).Pause {
                Pause(qfalse);
            }
        }
        Display_CloseCinematics();
    }
}

unsafe fn Item_CorrectedTextRect(item: *mut itemDef_t) -> *mut rectDef_t {
    let rect = &mut sh().correctedTextRect;
    *rect = rectDef_t { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    if !item.is_null() {
        *rect = (*item).textRect;
        if rect.w != 0.0 {
            rect.y -= rect.h;
        }
    }
    rect
}

#[allow(unused_assignments)]
pub unsafe extern "C-unwind" fn Menu_HandleKey(menu: *mut menuDef_t, key: c_int, down: qboolean) {
    let mut i: c_int;
    let mut item: *mut itemDef_t = null_mut();
    let mut inHandler: qboolean = qfalse;

    if inHandler != 0 {
        return;
    }

    inHandler = qtrue;
    if sh().g_waitingForKey != 0 && down != 0 {
        Item_Bind_HandleKey(sh().g_bindItem, key, down);
        inHandler = qfalse;
        return;
    }

    if sh().g_editingField != 0 && down != 0 {
        if Item_TextField_HandleKey(sh().g_editItem, key) == 0 {
            sh().g_editingField = qfalse;
            sh().g_editItem = null_mut();
            inHandler = qfalse;
            return;
        } else if key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int {
            sh().g_editingField = qfalse;
            sh().g_editItem = null_mut();
            Display_MouseMove(null_mut(), (*sh().DC).cursorx, (*sh().DC).cursory);
        } else if key == K_TAB as c_int || key == K_UPARROW as c_int || key == K_DOWNARROW as c_int {
            return;
        }
    }

    if menu.is_null() {
        inHandler = qfalse;
        return;
    }

    // see if the mouse is within the window bounds and if so is this a mouse click
    if down != 0
        && (*menu).window.flags & WINDOW_POPUP == 0
        && Rect_ContainsPoint(addr_of_mut!((*menu).window.rect), (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32) == 0
    {
        // bk001206 - parentheses
        if sh().inHandleKey == 0 && (key == K_MOUSE1 as c_int || key == K_MOUSE2 as c_int || key == K_MOUSE3 as c_int) {
            sh().inHandleKey = qtrue;
            Menus_HandleOOBClick(menu, key, down);
            sh().inHandleKey = qfalse;
            inHandler = qfalse;
            return;
        }
    }

    // get the item with focus
    i = 0;
    while i < (*menu).itemCount {
        if (*part_b_menu_item(menu, i)).window.flags & WINDOW_HASFOCUS != 0 {
            item = part_b_menu_item(menu, i);
        }
        i += 1;
    }

    if !item.is_null() {
        if Item_HandleKey(item, key, down) != 0 {
            Item_Action(item);
            inHandler = qfalse;
            return;
        }
    }

    if down == 0 {
        inHandler = qfalse;
        return;
    }

    // default handling
    match key as keyNum_t {
        K_F11 => {
            if (*sh().DC).getCVarValue.unwrap()(c"developer".as_ptr()) != 0.0 {
                sh().debugMode ^= 1;
            }
        }

        K_F12 => {
            if (*sh().DC).getCVarValue.unwrap()(c"developer".as_ptr()) != 0.0 {
                (*sh().DC).executeText.unwrap()(EXEC_APPEND as c_int, c"screenshot\n".as_ptr());
            }
        }
        K_KP_UPARROW | K_UPARROW => {
            Menu_SetPrevCursorItem(menu);
        }

        K_ESCAPE => {
            if sh().g_waitingForKey == 0 && !(*menu).onESC.is_null() {
                // Found in the C: only it.parent is set on this stack
                // item; the rest is zeroed here.
                let mut it: itemDef_t = std::mem::zeroed();
                it.parent = menu as *mut c_void;
                Item_RunScript(&mut it, (*menu).onESC);
            }
        }
        K_TAB | K_KP_DOWNARROW | K_DOWNARROW => {
            Menu_SetNextCursorItem(menu);
        }

        K_MOUSE1 | K_MOUSE2 => {
            if !item.is_null() {
                if (*item).type_ == ITEM_TYPE_TEXT {
                    if Rect_ContainsPoint(Item_CorrectedTextRect(item), (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32) != 0 {
                        Item_Action(item);
                    }
                } else if (*item).type_ == ITEM_TYPE_EDITFIELD || (*item).type_ == ITEM_TYPE_NUMERICFIELD {
                    if Rect_ContainsPoint(addr_of_mut!((*item).window.rect), (*sh().DC).cursorx as f32, (*sh().DC).cursory as f32)
                        != 0
                    {
                        (*item).cursorPos = 0;
                        sh().g_editingField = qtrue;
                        sh().g_editItem = item;
                        (*sh().DC).setOverstrikeMode.unwrap()(qtrue);
                    }
                } else if Rect_ContainsPoint(
                    addr_of_mut!((*item).window.rect),
                    (*sh().DC).cursorx as f32,
                    (*sh().DC).cursory as f32,
                ) != 0
                {
                    Item_Action(item);
                }
            }
        }

        K_JOY1 | K_JOY2 | K_JOY3 | K_JOY4 | K_AUX1 | K_AUX2 | K_AUX3 | K_AUX4 | K_AUX5 | K_AUX6 | K_AUX7
        | K_AUX8 | K_AUX9 | K_AUX10 | K_AUX11 | K_AUX12 | K_AUX13 | K_AUX14 | K_AUX15 | K_AUX16 => {}
        K_KP_ENTER | K_ENTER => {
            if !item.is_null() {
                if (*item).type_ == ITEM_TYPE_EDITFIELD || (*item).type_ == ITEM_TYPE_NUMERICFIELD {
                    (*item).cursorPos = 0;
                    sh().g_editingField = qtrue;
                    sh().g_editItem = item;
                    (*sh().DC).setOverstrikeMode.unwrap()(qtrue);
                } else {
                    Item_Action(item);
                }
            }
        }
        _ => {}
    }
    inHandler = qfalse;
}

pub unsafe extern "C-unwind" fn ToWindowCoords(x: *mut f32, y: *mut f32, window: *mut windowDef_t) {
    if (*window).border != 0 {
        *x += (*window).borderSize;
        *y += (*window).borderSize;
    }
    *x += (*window).rect.x;
    *y += (*window).rect.y;
}

pub unsafe extern "C-unwind" fn Item_SetTextExtents(
    item: *mut itemDef_t,
    width: *mut c_int,
    height: *mut c_int,
    text: *const c_char,
) {
    let textPtr: *const c_char = if !text.is_null() { text } else { (*item).text };

    if textPtr.is_null() {
        return;
    }

    *width = c_ftoi((*item).textRect.w);
    *height = c_ftoi((*item).textRect.h);

    // keeps us from computing the widths and heights more than once
    if *width == 0 || ((*item).type_ == ITEM_TYPE_OWNERDRAW && (*item).textalignment == ITEM_ALIGN_CENTER) {
        let mut originalWidth: c_int = (*sh().DC).textWidth.unwrap()((*item).text, (*item).textscale, 0);

        if (*item).type_ == ITEM_TYPE_OWNERDRAW
            && ((*item).textalignment == ITEM_ALIGN_CENTER || (*item).textalignment == ITEM_ALIGN_RIGHT)
        {
            originalWidth =
                originalWidth.wrapping_add((*sh().DC).ownerDrawWidth.unwrap()((*item).window.ownerDraw, (*item).textscale));
        } else if (*item).type_ == ITEM_TYPE_EDITFIELD
            && (*item).textalignment == ITEM_ALIGN_CENTER
            && !(*item).cvar.is_null()
        {
            let mut buff: [c_char; 256] = [0; 256];
            (*sh().DC).getCVarString.unwrap()((*item).cvar, buff.as_mut_ptr(), 256);
            originalWidth = originalWidth.wrapping_add((*sh().DC).textWidth.unwrap()(buff.as_ptr(), (*item).textscale, 0));
        }

        *width = (*sh().DC).textWidth.unwrap()(textPtr, (*item).textscale, 0);
        *height = (*sh().DC).textHeight.unwrap()(textPtr, (*item).textscale, 0);
        (*item).textRect.w = *width as f32;
        (*item).textRect.h = *height as f32;
        (*item).textRect.x = (*item).textalignx;
        (*item).textRect.y = (*item).textaligny;
        if (*item).textalignment == ITEM_ALIGN_RIGHT {
            (*item).textRect.x = (*item).textalignx - originalWidth as f32;
        } else if (*item).textalignment == ITEM_ALIGN_CENTER {
            (*item).textRect.x = (*item).textalignx - (originalWidth / 2) as f32;
        }

        ToWindowCoords(
            addr_of_mut!((*item).textRect.x),
            addr_of_mut!((*item).textRect.y),
            addr_of_mut!((*item).window),
        );
    }
}

pub unsafe extern "C-unwind" fn Item_TextColor(item: *mut itemDef_t, newColor: *mut vec4_t) {
    let mut lowLight: vec4_t = [0.0; 4];
    let parent = (*item).parent as *mut menuDef_t;

    Fade(
        addr_of_mut!((*item).window.flags),
        addr_of_mut!((*item).window.foreColor[3]),
        (*parent).fadeClamp,
        addr_of_mut!((*item).window.nextTime),
        (*parent).fadeCycle,
        qtrue,
        (*parent).fadeAmount,
    );

    if (*item).window.flags & WINDOW_HASFOCUS != 0 {
        lowLight[0] = (0.8 * (*parent).focusColor[0] as f64) as f32;
        lowLight[1] = (0.8 * (*parent).focusColor[1] as f64) as f32;
        lowLight[2] = (0.8 * (*parent).focusColor[2] as f64) as f32;
        lowLight[3] = (0.8 * (*parent).focusColor[3] as f64) as f32;
        LerpColor(
            addr_of_mut!((*parent).focusColor) as *mut vec_t,
            lowLight.as_mut_ptr(),
            newColor as *mut vec_t,
            (0.5 + 0.5 * (((*sh().DC).realTime / PULSE_DIVISOR) as f64).sin()) as f32,
        );
    } else if (*item).textStyle == ITEM_TEXTSTYLE_BLINK && ((*sh().DC).realTime / BLINK_DIVISOR) & 1 == 0 {
        lowLight[0] = (0.8 * (*item).window.foreColor[0] as f64) as f32;
        lowLight[1] = (0.8 * (*item).window.foreColor[1] as f64) as f32;
        lowLight[2] = (0.8 * (*item).window.foreColor[2] as f64) as f32;
        lowLight[3] = (0.8 * (*item).window.foreColor[3] as f64) as f32;
        LerpColor(
            addr_of_mut!((*item).window.foreColor) as *mut vec_t,
            lowLight.as_mut_ptr(),
            newColor as *mut vec_t,
            (0.5 + 0.5 * (((*sh().DC).realTime / PULSE_DIVISOR) as f64).sin()) as f32,
        );
    } else {
        *newColor = (*item).window.foreColor;
        // items can be enabled and disabled based on cvars
    }

    if !(*item).enableCvar.is_null()
        && *(*item).enableCvar != 0
        && !(*item).cvarTest.is_null()
        && *(*item).cvarTest != 0
    {
        if (*item).cvarFlags & (CVAR_ENABLE | CVAR_DISABLE) != 0 && Item_EnableShowViaCvar(item, CVAR_ENABLE) == 0 {
            *newColor = (*parent).disableColor;
        }
    }
}

pub unsafe extern "C-unwind" fn Item_Text_AutoWrapped_Paint(item: *mut itemDef_t) {
    let mut text: [c_char; 1024] = [0; 1024];
    let mut p: *const c_char;
    let textPtr: *const c_char;
    let mut newLinePtr: *const c_char;
    let mut buff: [c_char; 1024] = [0; 1024];
    let mut width: c_int = 0;
    let mut height: c_int = 0;
    let mut len: c_int;
    let mut textWidth: c_int;
    let mut newLine: c_int;
    let mut newLineWidth: c_int;
    let mut y: f32;
    let mut color: vec4_t = [0.0; 4];

    textWidth = 0;
    newLinePtr = null();

    if (*item).text.is_null() {
        if (*item).cvar.is_null() {
            return;
        } else {
            (*sh().DC).getCVarString.unwrap()((*item).cvar, text.as_mut_ptr(), 1024);
            textPtr = text.as_ptr();
        }
    } else {
        textPtr = (*item).text;
    }
    if *textPtr == 0 {
        return;
    }
    Item_TextColor(item, &mut color);
    Item_SetTextExtents(item, &mut width, &mut height, textPtr);

    y = (*item).textaligny;
    len = 0;
    buff[0] = 0;
    newLine = 0;
    newLineWidth = 0;
    p = textPtr;
    while !p.is_null() {
        if *p == b' ' as c_char || *p == b'\t' as c_char || *p == b'\n' as c_char || *p == 0 {
            newLine = len;
            newLinePtr = p.add(1);
            newLineWidth = textWidth;
        }
        textWidth = (*sh().DC).textWidth.unwrap()(buff.as_ptr(), (*item).textscale, 0);
        if (newLine != 0 && textWidth as f32 > (*item).window.rect.w) || *p == b'\n' as c_char || *p == 0 {
            if len != 0 {
                if (*item).textalignment == ITEM_ALIGN_LEFT {
                    (*item).textRect.x = (*item).textalignx;
                } else if (*item).textalignment == ITEM_ALIGN_RIGHT {
                    (*item).textRect.x = (*item).textalignx - newLineWidth as f32;
                } else if (*item).textalignment == ITEM_ALIGN_CENTER {
                    (*item).textRect.x = (*item).textalignx - (newLineWidth / 2) as f32;
                }
                (*item).textRect.y = y;
                ToWindowCoords(
                    addr_of_mut!((*item).textRect.x),
                    addr_of_mut!((*item).textRect.y),
                    addr_of_mut!((*item).window),
                );
                //
                buff[newLine as usize] = 0;
                (*sh().DC).drawText.unwrap()(
                    (*item).textRect.x,
                    (*item).textRect.y,
                    (*item).textscale,
                    color.as_mut_ptr(),
                    buff.as_ptr(),
                    0.0,
                    0,
                    (*item).textStyle,
                );
            }
            if *p == 0 {
                break;
            }
            //
            y += height.wrapping_add(5) as f32;
            p = newLinePtr;
            len = 0;
            newLine = 0;
            newLineWidth = 0;
            continue;
        }
        // Found in the C: a run of over 1023 characters with no break
        // writes past buff; the copy stops at the bound here.
        if len as usize >= buff.len() - 1 {
            break;
        }
        buff[len as usize] = *p;
        len += 1;
        p = p.add(1);
        buff[len as usize] = 0;
    }
}
