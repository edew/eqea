/* sdl_glimp.c, with its static functions and variables reachable from the
   tests */
#include "sdl/sdl_glimp.c"

const char *ref_Q_stristr( const char *s, const char *find ) { return Q_stristr( s, find ); }
void ref_GLW_InitExtensions( void ) { GLW_InitExtensions(); }
qboolean *ref_p_vk_up( void ) { return &vk_up; }
cvar_t **ref_p_r_vkValidation( void ) { return &r_vkValidation; }
