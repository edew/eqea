/* The renderer, client and sound globals q3sdl uses (tr_init.c,
   cl_main.c, snd_dma.c), for its test binary. ri prints to the shim's
   output buffer. Built with the sdl-engine feature only.

   Part of the GPL Quake III Arena source port, GPLv2 or later. */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "renderer/tr_local.h"
#include "client/client.h"
#include "client/snd_local.h"

void plt_printf( const char *fmt, ... );
void plt_flush_output( void );
cvar_t *plt_cvar( const char *name, const char *value );

glconfig_t glConfig;
glstate_t glState;
refimport_t ri;
clientStatic_t cls;
dma_t dma;

cvar_t *r_mode;
cvar_t *r_fullscreen;
cvar_t *r_allowExtensions;
cvar_t *r_ext_compressed_textures;
cvar_t *r_ext_multitexture;
cvar_t *r_ext_compiled_vertex_array;
cvar_t *r_ext_texture_env_add;
cvar_t *r_glDriver;
cvar_t *r_swapInterval;
cvar_t *r_logFile;

int plt_sizeof_glconfig_t( void ) { return sizeof( glconfig_t ); }
int plt_sizeof_glstate_t( void ) { return sizeof( glstate_t ); }
int plt_sizeof_refimport_t( void ) { return sizeof( refimport_t ); }
int plt_sizeof_clientStatic_t( void ) { return sizeof( clientStatic_t ); }
int plt_offsetof_keyCatchers( void ) { return (int)( (char *)&cls.keyCatchers - (char *)&cls ); }
int plt_sizeof_dma_t( void ) { return sizeof( dma_t ); }

static void QDECL ri_Printf( int printLevel, const char *fmt, ... ) {
	char buf[16384];
	va_list ap;
	va_start( ap, fmt );
	vsnprintf( buf, sizeof( buf ), fmt, ap );
	va_end( ap );
	plt_printf( "%s", buf );
}

/* ri.Error longjmps in the game; tests reach it only in child processes */
static void QDECL ri_Error( int errorLevel, const char *fmt, ... ) {
	char buf[16384];
	va_list ap;
	va_start( ap, fmt );
	vsnprintf( buf, sizeof( buf ), fmt, ap );
	va_end( ap );
	plt_printf( "ri.Error(%d): %s", errorLevel, buf );
	plt_flush_output();
	_exit( 71 );
}

/* The port's ri.Printf and ri.Error take the message formatted (q3types'
   refimport_t; the port formats at the call site) */
static void ri_PrintMsg( int printLevel, const char *msg ) {
	ri_Printf( printLevel, "%s", msg );
}

static void ri_ErrorMsg( int errorLevel, const char *msg ) {
	ri_Error( errorLevel, "%s", msg );
}

/* ri, and the renderer cvars at their tr_init.c defaults */
void plt_sdl_init( void ) {
	ri.Printf = (void (QDECL *)( int, const char *, ... ))ri_PrintMsg;
	ri.Error = (void (QDECL *)( int, const char *, ... ))ri_ErrorMsg;
	ri.Cvar_Get = Cvar_Get;
	ri.Cvar_Set = Cvar_Set;
	r_mode = plt_cvar( "r_mode", "3" );
	r_fullscreen = plt_cvar( "r_fullscreen", "1" );
	r_allowExtensions = plt_cvar( "r_allowExtensions", "1" );
	r_ext_compressed_textures = plt_cvar( "r_ext_compressed_textures", "0" );
	r_ext_multitexture = plt_cvar( "r_ext_multitexture", "1" );
	r_ext_compiled_vertex_array = plt_cvar( "r_ext_compiled_vertex_array", "1" );
	r_ext_texture_env_add = plt_cvar( "r_ext_texture_env_add", "1" );
	r_glDriver = plt_cvar( "r_glDriver", "vulkan" );
	r_swapInterval = plt_cvar( "r_swapInterval", "0" );
	r_logFile = plt_cvar( "r_logFile", "0" );
}

/* as tr_init.c's */
typedef struct vidmode_s {
	const char *description;
	int width, height;
	float pixelAspect;
} vidmode_t;

static vidmode_t r_vidModes[] = {
	{ "Mode  0: 320x240", 320, 240, 1 },
	{ "Mode  1: 400x300", 400, 300, 1 },
	{ "Mode  2: 512x384", 512, 384, 1 },
	{ "Mode  3: 640x480", 640, 480, 1 },
	{ "Mode  4: 800x600", 800, 600, 1 },
	{ "Mode  5: 960x720", 960, 720, 1 },
	{ "Mode  6: 1024x768", 1024, 768, 1 },
	{ "Mode  7: 1152x864", 1152, 864, 1 },
	{ "Mode  8: 1280x1024", 1280, 1024, 1 },
	{ "Mode  9: 1600x1200", 1600, 1200, 1 },
	{ "Mode 10: 2048x1536", 2048, 1536, 1 },
	{ "Mode 11: 856x480 (wide)", 856, 480, 1 }
};
static int s_numVidModes = ( sizeof( r_vidModes ) / sizeof( r_vidModes[0] ) );

qboolean R_GetModeInfo( int *width, int *height, float *windowAspect, int mode ) {
	vidmode_t *vm;

	if ( mode < -1 ) {
		return qfalse;
	}
	if ( mode >= s_numVidModes ) {
		return qfalse;
	}
	if ( mode == -1 ) {
		*width = 640;
		*height = 480;
		*windowAspect = 1;
		return qtrue;
	}
	vm = &r_vidModes[mode];
	*width = vm->width;
	*height = vm->height;
	*windowAspect = (float)vm->width / ( vm->height * vm->pixelAspect );
	return qtrue;
}
