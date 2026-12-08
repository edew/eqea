/* sdl_input.c, with its static functions and variables reachable from the
   tests */
#include "sdl/sdl_input.c"

int ref_IN_TranslateKey( SDL_Keycode key ) { return IN_TranslateKey( key ); }
void ref_IN_KeyEvent( const SDL_KeyboardEvent *e ) { IN_KeyEvent( e ); }
void ref_IN_TextEvent( const char *text ) { IN_TextEvent( text ); }
void ref_IN_MouseButton( Uint8 button, qboolean down ) { IN_MouseButton( button, down ); }
void ref_IN_SendMouseMotion( void ) { IN_SendMouseMotion(); }
void ref_IN_JoyAxis( int axis, Sint16 value ) { IN_JoyAxis( axis, value ); }
void ref_IN_ActivateMouse( void ) { IN_ActivateMouse(); }
void ref_IN_DeactivateMouse( void ) { IN_DeactivateMouse(); }

cvar_t **ref_p_in_mouse( void ) { return &in_mouse; }
cvar_t **ref_p_in_nograb( void ) { return &in_nograb; }
cvar_t **ref_p_in_joystick( void ) { return &in_joystick; }
cvar_t **ref_p_in_joystickDebug( void ) { return &in_joystickDebug; }
cvar_t **ref_p_joy_threshold( void ) { return &joy_threshold; }
qboolean *ref_p_mouse_active( void ) { return &mouse_active; }
float *ref_p_mouse_dx( void ) { return &mouse_dx; }
float *ref_p_mouse_dy( void ) { return &mouse_dy; }
SDL_Joystick **ref_p_joystick( void ) { return &joystick; }
