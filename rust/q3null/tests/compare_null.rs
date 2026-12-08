//! q3null against code/null (q3ref-platform's refnull_*, built with
//! DEDICATED and C_ONLY): what each stub returns, and what it does to the
//! engine (only CL_Init does something: it registers cl_shownet).
#![allow(non_snake_case, static_mut_refs)]

use q3null::{null_client as nc, null_input as ni, null_snddma as ns};
use q3ref_platform as cref;
use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

const INTS: &[c_int] = &[0, 1, -1, 7, 255, -32768, 65535, c_int::MAX, c_int::MIN];

#[test]
fn client() {
    let _g = LOCK.lock().unwrap();
    unsafe {
        cref::take_output();
        cref::refnull_CL_Init();
        let c = (cref::take_output(), cref::refnull_cl_shownet);
        nc::CL_Init();
        let r = (cref::take_output(), nc::cl_shownet);
        assert_eq!(c, r);
        assert_eq!(c.0, "[Cvar_Get cl_shownet 0 256]");
        assert!(!c.1.is_null());

        for &a in INTS {
            for &b in INTS {
                cref::refnull_CL_MouseEvent(a, b, a ^ b);
                nc::CL_MouseEvent(a, b, a ^ b);
                cref::refnull_CL_JoystickEvent(a, b, 3);
                nc::CL_JoystickEvent(a, b, 3);
                cref::refnull_CL_KeyEvent(a, b, a as u32);
                nc::CL_KeyEvent(a, b, a as u32);
            }
            cref::refnull_Key_WriteBindings(a);
            nc::Key_WriteBindings(a);
            cref::refnull_CL_Frame(a);
            nc::CL_Frame(a);
            cref::refnull_CL_CharEvent(a);
            nc::CL_CharEvent(a);
            cref::refnull_CL_Disconnect(a);
            nc::CL_Disconnect(a);
        }
        let adr = cref::NetAdr { type_: 4, ip: [1, 2, 3, 4], ipx: [9; 10], port: 1234 };
        cref::refnull_CL_PacketEvent(adr, null_mut());
        nc::CL_PacketEvent(std::mem::transmute::<cref::NetAdr, nc::netadr_t>(adr), null_mut());
        cref::refnull_CL_Shutdown();
        nc::CL_Shutdown();
        cref::refnull_CL_MapLoading();
        nc::CL_MapLoading();
        assert_eq!(cref::refnull_CL_GameCommand(), nc::CL_GameCommand());
        assert_eq!(cref::refnull_UI_GameCommand(), nc::UI_GameCommand());
        let s = c"say hi";
        cref::refnull_CL_ForwardCommandToServer(s.as_ptr());
        nc::CL_ForwardCommandToServer(s.as_ptr());
        cref::refnull_CL_ConsolePrint(s.as_ptr() as *mut c_char);
        nc::CL_ConsolePrint(s.as_ptr() as *mut c_char);
        cref::refnull_CL_InitKeyCommands();
        nc::CL_InitKeyCommands();
        cref::refnull_CL_CDDialog();
        nc::CL_CDDialog();
        cref::refnull_CL_FlushMemory();
        nc::CL_FlushMemory();
        cref::refnull_CL_StartHunkUsers();
        nc::CL_StartHunkUsers();
        cref::refnull_CL_ShutdownAll();
        nc::CL_ShutdownAll();
        for (k, c) in [(c"".as_ptr(), c"".as_ptr()), (c"ABCD".as_ptr(), std::ptr::null()), (std::ptr::null(), std::ptr::null())] {
            assert_eq!(cref::refnull_CL_CDKeyValidate(k, c), nc::CL_CDKeyValidate(k, c));
        }
        assert_eq!(cref::take_output(), "");
    }
}

#[test]
fn input_and_sound() {
    let _g = LOCK.lock().unwrap();
    unsafe {
        cref::take_output();
        cref::refnull_IN_Init();
        ni::IN_Init();
        cref::refnull_IN_Frame();
        ni::IN_Frame();
        cref::refnull_IN_Shutdown();
        ni::IN_Shutdown();
        cref::refnull_Sys_SendKeyEvents();
        ni::Sys_SendKeyEvents();

        assert_eq!(cref::refnull_SNDDMA_Init(), ns::SNDDMA_Init());
        assert_eq!(cref::refnull_SNDDMA_GetDMAPos(), ns::SNDDMA_GetDMAPos());
        cref::refnull_SNDDMA_BeginPainting();
        ns::SNDDMA_BeginPainting();
        cref::refnull_SNDDMA_Submit();
        ns::SNDDMA_Submit();
        cref::refnull_SNDDMA_Shutdown();
        ns::SNDDMA_Shutdown();
        for name in [c"sound/misc/menu1.wav".as_ptr(), c"".as_ptr()] {
            for compressed in [0, 1] {
                assert_eq!(cref::refnull_S_RegisterSound(name, compressed), ns::S_RegisterSound(name, compressed));
            }
        }
        for &a in INTS {
            cref::refnull_S_StartLocalSound(a, a.wrapping_neg());
            ns::S_StartLocalSound(a, a.wrapping_neg());
        }
        cref::refnull_S_ClearSoundBuffer();
        ns::S_ClearSoundBuffer();
        assert_eq!(cref::take_output(), "");

        // q3null's GLimp_Shutdown (not in code/null) does nothing; the
        // shim's weak one would log
        q3null::GLimp_Shutdown();
        extern "C" {
            fn GLimp_Shutdown();
        }
        GLimp_Shutdown();
        assert_eq!(cref::take_output(), "");
        let _: *mut c_void = null_mut();
    }
}
