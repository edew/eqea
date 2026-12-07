/*
===========================================================================
Copyright (C) 1999-2005 Id Software, Inc.

This file is part of Quake III Arena source code.

Quake III Arena source code is free software; you can redistribute it
and/or modify it under the terms of the GNU General Public License as
published by the Free Software Foundation; either version 2 of the License,
or (at your option) any later version.

Quake III Arena source code is distributed in the hope that it will be
useful, but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU General Public License for more details.

You should have received a copy of the GNU General Public License
along with Foobar; if not, write to the Free Software
Foundation, Inc., 51 Franklin St, Fifth Floor, Boston, MA  02110-1301  USA
===========================================================================
*/
/*
** sdl_input.c: keyboard, mouse and joystick through SDL3.
**
** Replaces the input half of linux_glimp.c (X11 events, DGA mouse) and
** linux_joystick.c. Keys become SE_KEY events with the same key numbers the
** X11 code produced, typed text becomes SE_CHAR, mouse motion SE_MOUSE.
*/

#include <SDL3/SDL.h>

#include "../client/client.h"
#include "../unix/linux_local.h"
#include "sdl_local.h"

static cvar_t *in_mouse;
static cvar_t *in_nograb;	// developer feature: don't grab the pointer
static cvar_t *in_joystick;
static cvar_t *in_joystickDebug;
static cvar_t *joy_threshold;

static qboolean mouse_active;
static float mouse_dx, mouse_dy;	// motion not yet sent, SDL3 reports floats

static SDL_Joystick *joystick;

/*
** IN_TranslateKey: SDL keycode to Quake key number, 0 for keys Quake
** doesn't have. Printable keys are their lower-case ASCII code.
*/
static int IN_TranslateKey( SDL_Keycode key ) {
	if ( key >= SDLK_SPACE && key < SDLK_DELETE ) {
		if ( key >= 'A' && key <= 'Z' ) {
			return key - 'A' + 'a';
		}
		return key;
	}

	switch ( key ) {
	case SDLK_TAB:			return K_TAB;
	case SDLK_RETURN:		return K_ENTER;
	case SDLK_ESCAPE:		return K_ESCAPE;
	case SDLK_BACKSPACE:	return K_BACKSPACE;
	case SDLK_CAPSLOCK:		return K_CAPSLOCK;
	case SDLK_POWER:		return K_POWER;
	case SDLK_PAUSE:		return K_PAUSE;
	case SDLK_UP:			return K_UPARROW;
	case SDLK_DOWN:			return K_DOWNARROW;
	case SDLK_LEFT:			return K_LEFTARROW;
	case SDLK_RIGHT:		return K_RIGHTARROW;
	case SDLK_LALT:
	case SDLK_RALT:			return K_ALT;
	case SDLK_LCTRL:
	case SDLK_RCTRL:		return K_CTRL;
	case SDLK_LSHIFT:
	case SDLK_RSHIFT:		return K_SHIFT;
	case SDLK_LGUI:
	case SDLK_RGUI:			return K_COMMAND;
	case SDLK_INSERT:		return K_INS;
	case SDLK_DELETE:		return K_DEL;
	case SDLK_PAGEDOWN:		return K_PGDN;
	case SDLK_PAGEUP:		return K_PGUP;
	case SDLK_HOME:			return K_HOME;
	case SDLK_END:			return K_END;
	case SDLK_F1:			return K_F1;
	case SDLK_F2:			return K_F2;
	case SDLK_F3:			return K_F3;
	case SDLK_F4:			return K_F4;
	case SDLK_F5:			return K_F5;
	case SDLK_F6:			return K_F6;
	case SDLK_F7:			return K_F7;
	case SDLK_F8:			return K_F8;
	case SDLK_F9:			return K_F9;
	case SDLK_F10:			return K_F10;
	case SDLK_F11:			return K_F11;
	case SDLK_F12:			return K_F12;
	case SDLK_F13:			return K_F13;
	case SDLK_F14:			return K_F14;
	case SDLK_F15:			return K_F15;
	case SDLK_KP_7:			return K_KP_HOME;
	case SDLK_KP_8:			return K_KP_UPARROW;
	case SDLK_KP_9:			return K_KP_PGUP;
	case SDLK_KP_4:			return K_KP_LEFTARROW;
	case SDLK_KP_5:			return K_KP_5;
	case SDLK_KP_6:			return K_KP_RIGHTARROW;
	case SDLK_KP_1:			return K_KP_END;
	case SDLK_KP_2:			return K_KP_DOWNARROW;
	case SDLK_KP_3:			return K_KP_PGDN;
	case SDLK_KP_ENTER:		return K_KP_ENTER;
	case SDLK_KP_0:			return K_KP_INS;
	case SDLK_KP_PERIOD:	return K_KP_DEL;
	case SDLK_KP_DIVIDE:	return K_KP_SLASH;
	case SDLK_KP_MINUS:		return K_KP_MINUS;
	case SDLK_KP_PLUS:		return K_KP_PLUS;
	case SDLK_NUMLOCKCLEAR:	return K_KP_NUMLOCK;
	case SDLK_KP_MULTIPLY:	return K_KP_STAR;
	case SDLK_KP_EQUALS:	return K_KP_EQUALS;
	default:				return 0;
	}
}

static void IN_ActivateMouse( void ) {
	if ( !in_mouse || !in_mouse->integer || !sdl_window || mouse_active ) {
		return;
	}
	if ( !in_nograb->integer ) {
		SDL_SetWindowRelativeMouseMode( sdl_window, true );
	}
	mouse_dx = mouse_dy = 0;
	mouse_active = qtrue;
}

static void IN_DeactivateMouse( void ) {
	if ( !mouse_active ) {
		return;
	}
	if ( sdl_window ) {
		SDL_SetWindowRelativeMouseMode( sdl_window, false );
	}
	mouse_active = qfalse;
}

static void IN_InitJoystick( void ) {
	SDL_JoystickID *ids;
	int count;

	if ( !in_joystick->integer ) {
		return;
	}
	if ( !SDL_WasInit( SDL_INIT_JOYSTICK ) && !SDL_InitSubSystem( SDL_INIT_JOYSTICK ) ) {
		Com_Printf( "Couldn't initialize joysticks: %s\n", SDL_GetError() );
		return;
	}
	ids = SDL_GetJoysticks( &count );
	if ( ids && count > 0 ) {
		joystick = SDL_OpenJoystick( ids[0] );
	}
	SDL_free( ids );
	if ( !joystick ) {
		Com_Printf( "No joystick found.\n" );
		return;
	}
	Com_Printf( "Joystick: %s, %d axes, %d buttons\n", SDL_GetJoystickName( joystick ),
		SDL_GetNumJoystickAxes( joystick ), SDL_GetNumJoystickButtons( joystick ) );
}

static void IN_ShutdownJoystick( void ) {
	if ( joystick ) {
		SDL_CloseJoystick( joystick );
		joystick = NULL;
	}
	if ( SDL_WasInit( SDL_INIT_JOYSTICK ) ) {
		SDL_QuitSubSystem( SDL_INIT_JOYSTICK );
	}
}

void IN_Init( void ) {
	Com_Printf( "\n------- Input Initialization -------\n" );
	in_mouse = Cvar_Get( "in_mouse", "1", CVAR_ARCHIVE );
	// the X11 code's DGA mouse: kept so configs that set it still work
	Cvar_Get( "in_dgamouse", "1", CVAR_ARCHIVE );
	in_nograb = Cvar_Get( "in_nograb", "0", 0 );
	in_joystick = Cvar_Get( "in_joystick", "0", CVAR_ARCHIVE | CVAR_LATCH );
	in_joystickDebug = Cvar_Get( "in_debugjoystick", "0", CVAR_TEMP );
	joy_threshold = Cvar_Get( "joy_threshold", "0.15", CVAR_ARCHIVE );
	IN_InitJoystick();
	Com_Printf( "------------------------------------\n" );
}

void IN_Shutdown( void ) {
	IN_DeactivateMouse();
	IN_ShutdownJoystick();
}

/*
** IN_Frame: grab the mouse in game, release it to the desktop when the
** console is down in a window, as the X11 code did.
*/
void IN_Frame( void ) {
	qboolean want;

	want = qtrue;
	if ( ( cls.keyCatchers & KEYCATCH_CONSOLE ) && !Cvar_VariableValue( "r_fullscreen" ) ) {
		want = qfalse;
	}
	if ( sdl_window && !( SDL_GetWindowFlags( sdl_window ) & SDL_WINDOW_INPUT_FOCUS ) ) {
		want = qfalse;
	}
	if ( want ) {
		IN_ActivateMouse();
	} else {
		IN_DeactivateMouse();
	}
}

void IN_Activate( void ) {
}

static void IN_KeyEvent( const SDL_KeyboardEvent *e ) {
	int key = IN_TranslateKey( e->key );

	if ( key ) {
		Sys_QueEvent( 0, SE_KEY, key, e->down, 0, NULL );
	}
	if ( !e->down ) {
		return;
	}
	// The console's line editing takes some control characters as SE_CHAR,
	// which X11 produced from the key press: backspace and ctrl-letter
	// (ctrl-v pastes, ctrl-a/e move, ctrl-h deletes...).
	if ( e->key == SDLK_BACKSPACE ) {
		Sys_QueEvent( 0, SE_CHAR, '\b', 0, 0, NULL );
	} else if ( ( e->mod & SDL_KMOD_CTRL ) && e->key >= 'a' && e->key <= 'z' ) {
		Sys_QueEvent( 0, SE_CHAR, e->key - 'a' + 1, 0, 0, NULL );
	}
}

/*
** IN_TextEvent: typed text, as Latin-1 characters (Quake's character set).
*/
static void IN_TextEvent( const char *text ) {
	const unsigned char *s = (const unsigned char *)text;

	while ( *s ) {
		int c;

		if ( *s < 0x80 ) {
			c = *s++;
		} else if ( ( *s & 0xe0 ) == 0xc0 && ( s[1] & 0xc0 ) == 0x80 ) {
			c = ( ( s[0] & 0x1f ) << 6 ) | ( s[1] & 0x3f );
			s += 2;
		} else {
			// outside Latin-1: skip the whole character
			s++;
			while ( ( *s & 0xc0 ) == 0x80 ) {
				s++;
			}
			continue;
		}
		if ( c >= 0x20 && c != 0x7f ) {
			Sys_QueEvent( 0, SE_CHAR, c, 0, 0, NULL );
		}
	}
}

static void IN_MouseButton( Uint8 button, qboolean down ) {
	int key;

	switch ( button ) {
	case SDL_BUTTON_LEFT:	key = K_MOUSE1; break;
	case SDL_BUTTON_RIGHT:	key = K_MOUSE2; break;
	case SDL_BUTTON_MIDDLE:	key = K_MOUSE3; break;
	case SDL_BUTTON_X1:		key = K_MOUSE4; break;
	case SDL_BUTTON_X2:		key = K_MOUSE5; break;
	default:				return;
	}
	Sys_QueEvent( 0, SE_KEY, key, down, 0, NULL );
}

static void IN_SendMouseMotion( void ) {
	int dx = (int)mouse_dx, dy = (int)mouse_dy;

	if ( dx || dy ) {
		Sys_QueEvent( 0, SE_MOUSE, dx, dy, 0, NULL );
		mouse_dx -= dx;
		mouse_dy -= dy;
	}
}

static void IN_JoyAxis( int axis, Sint16 value ) {
	if ( axis >= MAX_JOYSTICK_AXIS ) {
		return;
	}
	if ( in_joystickDebug->integer ) {
		Com_Printf( "joystick axis %d: %d\n", axis, value );
	}
	// a dead zone of joy_threshold, then the -127..127 range cl_input uses
	if ( abs( value ) < joy_threshold->value * 32767 ) {
		value = 0;
	}
	Sys_QueEvent( 0, SE_JOYSTICK_AXIS, axis, value / 256, 0, NULL );
}

/*
** Sys_SendKeyEvents: turn pending SDL events into Quake events.
*/
void Sys_SendKeyEvents( void ) {
	SDL_Event e;

	if ( !SDL_WasInit( SDL_INIT_VIDEO ) ) {
		return;
	}
	if ( sdl_window && !SDL_TextInputActive( sdl_window ) ) {
		SDL_StartTextInput( sdl_window );
	}

	while ( SDL_PollEvent( &e ) ) {
		switch ( e.type ) {
		case SDL_EVENT_KEY_DOWN:
		case SDL_EVENT_KEY_UP:
			IN_KeyEvent( &e.key );
			break;
		case SDL_EVENT_TEXT_INPUT:
			IN_TextEvent( e.text.text );
			break;
		case SDL_EVENT_MOUSE_MOTION:
			if ( mouse_active ) {
				mouse_dx += e.motion.xrel;
				mouse_dy += e.motion.yrel;
			}
			break;
		case SDL_EVENT_MOUSE_BUTTON_DOWN:
		case SDL_EVENT_MOUSE_BUTTON_UP:
			if ( mouse_active ) {
				IN_MouseButton( e.button.button, e.button.down );
			}
			break;
		case SDL_EVENT_MOUSE_WHEEL:
			if ( e.wheel.y > 0 ) {
				Sys_QueEvent( 0, SE_KEY, K_MWHEELUP, qtrue, 0, NULL );
				Sys_QueEvent( 0, SE_KEY, K_MWHEELUP, qfalse, 0, NULL );
			} else if ( e.wheel.y < 0 ) {
				Sys_QueEvent( 0, SE_KEY, K_MWHEELDOWN, qtrue, 0, NULL );
				Sys_QueEvent( 0, SE_KEY, K_MWHEELDOWN, qfalse, 0, NULL );
			}
			break;
		case SDL_EVENT_JOYSTICK_BUTTON_DOWN:
		case SDL_EVENT_JOYSTICK_BUTTON_UP:
			if ( e.jbutton.button < 32 ) {
				Sys_QueEvent( 0, SE_KEY, K_JOY1 + e.jbutton.button, e.jbutton.down, 0, NULL );
			}
			break;
		case SDL_EVENT_JOYSTICK_AXIS_MOTION:
			IN_JoyAxis( e.jaxis.axis, e.jaxis.value );
			break;
		case SDL_EVENT_WINDOW_FOCUS_LOST:
			IN_DeactivateMouse();
			break;
		case SDL_EVENT_QUIT:
			Cbuf_ExecuteText( EXEC_APPEND, "quit\n" );
			break;
		default:
			break;
		}
	}
	IN_SendMouseMotion();
}

/*
** The joystick is read through events in Sys_SendKeyEvents; these keep the
** linux_local.h interface.
*/
void IN_JoyMove( void ) {
}
