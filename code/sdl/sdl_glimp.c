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
** sdl_glimp.c: the window, through SDL3, and the Vulkan backend.
**
** Replaces linux_glimp.c (X11, GLX, XFree86-VidMode). The renderer calls
** GLimp_Init, GLimp_Shutdown, GLimp_EndFrame, GLimp_SetGamma and the SMP
** hooks. There is no OpenGL: the window gets a Vulkan surface and the GL
** entry points the renderer calls come from the q3vk library (rust/q3vk),
** which implements them on Vulkan. r_glDriver is always "vulkan".
*/

#include <SDL3/SDL.h>
#include <SDL3/SDL_vulkan.h>

#include "../renderer/tr_local.h"
#include "../client/client.h"
#include "../unix/linux_local.h"
#include "../unix/unix_glw.h"
#include "sdl_local.h"
#include "qvk.h"

#define WINDOW_TITLE	"Quake III: Arena"

typedef enum {
	RSERR_OK,
	RSERR_INVALID_FULLSCREEN,
	RSERR_INVALID_MODE,
	RSERR_UNKNOWN
} rserr_t;

glwstate_t glw_state;

SDL_Window *sdl_window;

static cvar_t *r_vkValidation;
static qboolean vk_up;

static void GLW_VkPrint( const char *msg ) {
	ri.Printf( PRINT_ALL, "%s", msg );
}

static int GLW_VkCreateSurface( uint64_t instance, uint64_t *surface ) {
	VkSurfaceKHR s;

	if ( !SDL_Vulkan_CreateSurface( sdl_window, (VkInstance)(uintptr_t)instance, NULL, &s ) ) {
		ri.Printf( PRINT_ALL, "SDL_Vulkan_CreateSurface: %s\n", SDL_GetError() );
		return 0;
	}
	*surface = (uint64_t)s;
	return 1;
}

/*
** GLW_SetModeVulkan: a window with a Vulkan surface, and the q3vk device
** for it. Always 24-bit colour, 24-bit depth and 8-bit stencil.
*/
static rserr_t GLW_SetModeVulkan( qboolean fullscreen ) {
	SDL_WindowFlags flags = SDL_WINDOW_VULKAN | SDL_WINDOW_HIDDEN;
	qvk_init_t init;
	Uint32 count = 0;

	if ( fullscreen ) {
		flags |= SDL_WINDOW_FULLSCREEN;
	}
	sdl_window = SDL_CreateWindow( WINDOW_TITLE, glConfig.vidWidth, glConfig.vidHeight, flags );
	if ( !sdl_window ) {
		ri.Printf( PRINT_ALL, "Couldn't create a Vulkan window: %s\n", SDL_GetError() );
		return RSERR_INVALID_MODE;
	}
	if ( fullscreen ) {
		SDL_DisplayMode closest;
		SDL_DisplayID display = SDL_GetDisplayForWindow( sdl_window );

		if ( SDL_GetClosestFullscreenDisplayMode( display, glConfig.vidWidth, glConfig.vidHeight,
				0.0f, false, &closest ) ) {
			SDL_SetWindowFullscreenMode( sdl_window, &closest );
			glConfig.displayFrequency = (int)closest.refresh_rate;
		}
	}
	SDL_SetWindowResizable( sdl_window, false );
	SDL_ShowWindow( sdl_window );
	SDL_SyncWindow( sdl_window );

	memset( &init, 0, sizeof( init ) );
	init.print = GLW_VkPrint;
	init.create_surface = GLW_VkCreateSurface;
	init.instance_extensions = SDL_Vulkan_GetInstanceExtensions( &count );
	init.num_instance_extensions = count;
	init.width = glConfig.vidWidth;
	init.height = glConfig.vidHeight;
	init.validation = r_vkValidation->integer;
	init.swap_interval = r_swapInterval->integer;
	if ( !init.instance_extensions || !qvk_init( &init ) ) {
		ri.Printf( PRINT_ALL, "Couldn't start Vulkan\n" );
		SDL_DestroyWindow( sdl_window );
		sdl_window = NULL;
		return RSERR_INVALID_MODE;
	}
	vk_up = qtrue;
	r_swapInterval->modified = qfalse;
	ri.Printf( PRINT_ALL, "Using 8/8/8 Color bits, 24 depth, 8 stencil display.\n" );
	glConfig.colorBits = 24;
	glConfig.depthBits = 24;
	glConfig.stencilBits = 8;
	glConfig.isFullscreen = fullscreen;
	ri.Printf( PRINT_ALL, "GL_RENDERER: %s\n", (const char *)qglGetString( GL_RENDERER ) );
	return RSERR_OK;
}

/*
** GLW_SetMode
*/
static rserr_t GLW_SetMode( int mode, qboolean fullscreen ) {
	ri.Printf( PRINT_ALL, "Initializing OpenGL display\n" );
	ri.Printf( PRINT_ALL, "...setting mode %d:", mode );
	if ( !R_GetModeInfo( &glConfig.vidWidth, &glConfig.vidHeight, &glConfig.windowAspect, mode ) ) {
		ri.Printf( PRINT_ALL, " invalid mode\n" );
		return RSERR_INVALID_MODE;
	}
	ri.Printf( PRINT_ALL, " %d %d\n", glConfig.vidWidth, glConfig.vidHeight );
	return GLW_SetModeVulkan( fullscreen );
}

static qboolean GLW_StartDriverAndSetMode( int mode, qboolean fullscreen ) {
	rserr_t err;

	if ( fullscreen && ri.Cvar_Get( "in_nograb", "0", 0 )->integer ) {
		ri.Printf( PRINT_ALL, "Fullscreen not allowed with in_nograb 1\n" );
		ri.Cvar_Set( "r_fullscreen", "0" );
		r_fullscreen->modified = qfalse;
		fullscreen = qfalse;
	}

	err = GLW_SetMode( mode, fullscreen );
	switch ( err ) {
	case RSERR_INVALID_FULLSCREEN:
		ri.Printf( PRINT_ALL, "...WARNING: fullscreen unavailable in this mode\n" );
		return qfalse;
	case RSERR_INVALID_MODE:
		ri.Printf( PRINT_ALL, "...WARNING: could not set the given mode (%d)\n", mode );
		return qfalse;
	default:
		break;
	}
	return qtrue;
}

static qboolean GLW_LoadOpenGL( const char *name ) {
	qboolean fullscreen;

	ri.Printf( PRINT_ALL, "...loading %s: ", name );
	if ( !QGL_Init( name ) ) {
		ri.Printf( PRINT_ALL, "failed\n" );
		QGL_Shutdown();
		return qfalse;
	}
	fullscreen = r_fullscreen->integer;
	if ( !GLW_StartDriverAndSetMode( r_mode->integer, fullscreen ) ) {
		if ( r_mode->integer == 3 || !GLW_StartDriverAndSetMode( 3, fullscreen ) ) {
			GLimp_Shutdown();
			return qfalse;
		}
	}
	return qtrue;
}

/*
** Q_stristr: case-insensitive strstr, as linux_glimp.c had
*/
static const char *Q_stristr( const char *s, const char *find ) {
	char c, sc;
	size_t len;

	if ( ( c = *find++ ) != 0 ) {
		if ( c >= 'a' && c <= 'z' ) {
			c -= ( 'a' - 'A' );
		}
		len = strlen( find );
		do {
			do {
				if ( ( sc = *s++ ) == 0 ) {
					return NULL;
				}
				if ( sc >= 'a' && sc <= 'z' ) {
					sc -= ( 'a' - 'A' );
				}
			} while ( sc != c );
		} while ( Q_stricmpn( s, find, len ) != 0 );
		s--;
	}
	return s;
}

static void *GLW_GetProcAddress( const char *name ) {
	return qvk_get_proc_address( name );
}

/*
** GLW_InitExtensions: the extensions linux_glimp.c used, chosen the same way.
*/
static void GLW_InitExtensions( void ) {
	if ( !r_allowExtensions->integer ) {
		ri.Printf( PRINT_ALL, "*** IGNORING OPENGL EXTENSIONS ***\n" );
		return;
	}

	ri.Printf( PRINT_ALL, "Initializing OpenGL extensions\n" );

	// GL_S3_s3tc
	glConfig.textureCompression = TC_NONE;
	if ( Q_stristr( glConfig.extensions_string, "GL_S3_s3tc" ) ) {
		if ( r_ext_compressed_textures->value ) {
			glConfig.textureCompression = TC_S3TC;
			ri.Printf( PRINT_ALL, "...using GL_S3_s3tc\n" );
		} else {
			ri.Printf( PRINT_ALL, "...ignoring GL_S3_s3tc\n" );
		}
	} else {
		ri.Printf( PRINT_ALL, "...GL_S3_s3tc not found\n" );
	}

	// GL_EXT_texture_env_add
	glConfig.textureEnvAddAvailable = qfalse;
	if ( Q_stristr( glConfig.extensions_string, "EXT_texture_env_add" ) ) {
		if ( r_ext_texture_env_add->integer ) {
			glConfig.textureEnvAddAvailable = qtrue;
			ri.Printf( PRINT_ALL, "...using GL_EXT_texture_env_add\n" );
		} else {
			ri.Printf( PRINT_ALL, "...ignoring GL_EXT_texture_env_add\n" );
		}
	} else {
		ri.Printf( PRINT_ALL, "...GL_EXT_texture_env_add not found\n" );
	}

	// GL_ARB_multitexture
	qglMultiTexCoord2fARB = NULL;
	qglActiveTextureARB = NULL;
	qglClientActiveTextureARB = NULL;
	if ( Q_stristr( glConfig.extensions_string, "GL_ARB_multitexture" ) ) {
		if ( r_ext_multitexture->value ) {
			qglMultiTexCoord2fARB = (PFNGLMULTITEXCOORD2FARBPROC)GLW_GetProcAddress( "glMultiTexCoord2fARB" );
			qglActiveTextureARB = (PFNGLACTIVETEXTUREARBPROC)GLW_GetProcAddress( "glActiveTextureARB" );
			qglClientActiveTextureARB = (PFNGLCLIENTACTIVETEXTUREARBPROC)GLW_GetProcAddress( "glClientActiveTextureARB" );
			if ( qglActiveTextureARB ) {
				qglGetIntegerv( GL_MAX_ACTIVE_TEXTURES_ARB, &glConfig.maxActiveTextures );
				if ( glConfig.maxActiveTextures > 1 ) {
					ri.Printf( PRINT_ALL, "...using GL_ARB_multitexture\n" );
				} else {
					qglMultiTexCoord2fARB = NULL;
					qglActiveTextureARB = NULL;
					qglClientActiveTextureARB = NULL;
					ri.Printf( PRINT_ALL, "...not using GL_ARB_multitexture, < 2 texture units\n" );
				}
			}
		} else {
			ri.Printf( PRINT_ALL, "...ignoring GL_ARB_multitexture\n" );
		}
	} else {
		ri.Printf( PRINT_ALL, "...GL_ARB_multitexture not found\n" );
	}

	// GL_EXT_compiled_vertex_array
	if ( Q_stristr( glConfig.extensions_string, "GL_EXT_compiled_vertex_array" ) ) {
		if ( r_ext_compiled_vertex_array->value ) {
			ri.Printf( PRINT_ALL, "...using GL_EXT_compiled_vertex_array\n" );
			qglLockArraysEXT = (void ( APIENTRY * )( int, int ))GLW_GetProcAddress( "glLockArraysEXT" );
			qglUnlockArraysEXT = (void ( APIENTRY * )( void ))GLW_GetProcAddress( "glUnlockArraysEXT" );
			if ( !qglLockArraysEXT || !qglUnlockArraysEXT ) {
				ri.Error( ERR_FATAL, "bad getprocaddress" );
			}
		} else {
			ri.Printf( PRINT_ALL, "...ignoring GL_EXT_compiled_vertex_array\n" );
		}
	} else {
		ri.Printf( PRINT_ALL, "...GL_EXT_compiled_vertex_array not found\n" );
	}
}

/*
** GLimp_Init
*/
void GLimp_Init( void ) {
	char buf[1024];
	cvar_t *lastValidRenderer = ri.Cvar_Get( "r_lastValidRenderer", "(uninitialized)", CVAR_ARCHIVE );

	// -1: on when q3vk is a debug build
	r_vkValidation = ri.Cvar_Get( "r_vkValidation", "-1", CVAR_ARCHIVE | CVAR_LATCH );

	InitSig();

	// the Vulkan backend is the only driver; a config or the UI may still
	// name an OpenGL library, which is ignored
	if ( Q_stricmp( r_glDriver->string, QVK_DRIVER_NAME ) ) {
		ri.Printf( PRINT_ALL, "r_glDriver %s ignored: no OpenGL in this build, using %s\n",
			r_glDriver->string, QVK_DRIVER_NAME );
	}

	if ( !SDL_WasInit( SDL_INIT_VIDEO ) && !SDL_InitSubSystem( SDL_INIT_VIDEO ) ) {
		ri.Error( ERR_FATAL, "GLimp_Init() - SDL_Init(SDL_INIT_VIDEO) failed: %s\n", SDL_GetError() );
	}
	ri.Printf( PRINT_ALL, "SDL %d.%d.%d, video driver %s\n", SDL_VERSIONNUM_MAJOR( SDL_GetVersion() ),
		SDL_VERSIONNUM_MINOR( SDL_GetVersion() ), SDL_VERSIONNUM_MICRO( SDL_GetVersion() ),
		SDL_GetCurrentVideoDriver() );

	if ( !GLW_LoadOpenGL( QVK_DRIVER_NAME ) ) {
		ri.Error( ERR_FATAL, "GLimp_Init() - could not start the Vulkan backend\n" );
	}

	// these values force the UI to disable driver selection
	glConfig.driverType = GLDRV_ICD;
	glConfig.hardwareType = GLHW_GENERIC;

	Q_strncpyz( glConfig.vendor_string, (const char *)qglGetString( GL_VENDOR ), sizeof( glConfig.vendor_string ) );
	Q_strncpyz( glConfig.renderer_string, (const char *)qglGetString( GL_RENDERER ), sizeof( glConfig.renderer_string ) );
	if ( *glConfig.renderer_string && glConfig.renderer_string[strlen( glConfig.renderer_string ) - 1] == '\n' ) {
		glConfig.renderer_string[strlen( glConfig.renderer_string ) - 1] = 0;
	}
	Q_strncpyz( glConfig.version_string, (const char *)qglGetString( GL_VERSION ), sizeof( glConfig.version_string ) );
	Q_strncpyz( glConfig.extensions_string, (const char *)qglGetString( GL_EXTENSIONS ), sizeof( glConfig.extensions_string ) );

	// on a new renderer, reset the cvars the X11 code reset (the old
	// chipset workarounds are for hardware SDL3 can't drive)
	Q_strncpyz( buf, glConfig.renderer_string, sizeof( buf ) );
	Q_strlwr( buf );
	if ( Q_stricmp( lastValidRenderer->string, glConfig.renderer_string ) ) {
		ri.Cvar_Set( "r_textureMode", "GL_LINEAR_MIPMAP_NEAREST" );
		ri.Cvar_Set( "r_picmip", "1" );
	}
	ri.Cvar_Set( "r_lastValidRenderer", glConfig.renderer_string );

	GLW_InitExtensions();

	// SDL3 has no gamma ramps: the renderer applies r_gamma to textures
	glConfig.deviceSupportsGamma = qfalse;

	InitSig();
}

/*
** GLimp_Shutdown
*/
void GLimp_Shutdown( void ) {
	IN_Shutdown();
	if ( vk_up ) {
		qvk_shutdown();
		vk_up = qfalse;
	}
	if ( sdl_window ) {
		SDL_DestroyWindow( sdl_window );
		sdl_window = NULL;
	}
	if ( SDL_WasInit( SDL_INIT_VIDEO ) ) {
		SDL_QuitSubSystem( SDL_INIT_VIDEO );
	}
	memset( &glConfig, 0, sizeof( glConfig ) );
	memset( &glState, 0, sizeof( glState ) );
	QGL_Shutdown();
}

/*
** GLimp_EndFrame
*/
void GLimp_EndFrame( void ) {
	if ( vk_up ) {
		qvk_swap_buffers();
		if ( r_swapInterval->modified ) {
			qvk_set_swap_interval( r_swapInterval->integer );
			r_swapInterval->modified = qfalse;
		}
	}
}

/*
** GLimp_SetGamma: only called when deviceSupportsGamma, which it never is.
*/
void GLimp_SetGamma( unsigned char red[256], unsigned char green[256], unsigned char blue[256] ) {
}

void GLimp_LogComment( char *comment ) {
	if ( glw_state.log_fp ) {
		fprintf( glw_state.log_fp, "%s", comment );
	}
}

/*
** No SMP renderer thread: r_smp needs a second context current on another
** thread, which the original only did with GLX.
*/
qboolean GLimp_SpawnRenderThread( void ( *function )( void ) ) {
	ri.Printf( PRINT_WARNING, "ERROR: SMP support was disabled at compile time\n" );
	return qfalse;
}

void *GLimp_RendererSleep( void ) {
	return NULL;
}

void GLimp_FrontEndSleep( void ) {
}

void GLimp_WakeRenderer( void *data ) {
}
