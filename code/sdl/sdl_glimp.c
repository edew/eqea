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
** sdl_glimp.c: the OpenGL window and context, through SDL3.
**
** Replaces linux_glimp.c (X11, GLX, XFree86-VidMode). The renderer calls
** GLimp_Init, GLimp_Shutdown, GLimp_EndFrame, GLimp_SetGamma and the SMP
** hooks; the OpenGL entry points are loaded by linux_qgl.c through
** SDL_GL_GetProcAddress.
**
** With r_glDriver "vulkan" there is no GL context: the window gets a
** Vulkan surface and the GL entry points come from the q3vk library
** (rust/q3vk), which implements them on Vulkan.
*/

#include <SDL3/SDL.h>
#include <dlfcn.h>
#if __has_include( <GL/glx.h> )
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <GL/glx.h>
#define HAVE_GLX_HEADERS
#endif

#include "../renderer/tr_local.h"
#include "../client/client.h"
#include "../unix/linux_local.h"
#include "../unix/unix_glw.h"
#include "sdl_local.h"
#ifdef USE_VULKAN
#include <SDL3/SDL_vulkan.h>
#include "qvk.h"
#endif

#define WINDOW_TITLE	"Quake III: Arena"

typedef enum {
	RSERR_OK,
	RSERR_INVALID_FULLSCREEN,
	RSERR_INVALID_MODE,
	RSERR_UNKNOWN
} rserr_t;

glwstate_t glw_state;

SDL_Window *sdl_window;
static SDL_GLContext sdl_context;

static cvar_t *r_previousglDriver;
static cvar_t *r_allowSoftwareGL;

#ifdef USE_VULKAN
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
#endif

#ifdef HAVE_GLX_HEADERS
/*
** GLW_ChooseX11Visual
**
** On X11, pick the visual the way linux_glimp.c did, with glXChooseVisual,
** and make SDL use it. SDL's own choice (glXChooseFBConfig) prefers more
** colour bits, so it takes a visual with destination alpha where the
** original got none, and shaders that blend with GL_DST_ALPHA then render
** differently. Returns qfalse if no visual has these sizes.
*/
static qboolean GLW_ChooseX11Visual( int colorbits, int depthbits, int stencilbits ) {
	static void *libX11;
	static Display *( *pXOpenDisplay )( const char * );
	static int ( *pXCloseDisplay )( Display * );
	static int ( *pXFree )( void * );
	XVisualInfo *( *pglXChooseVisual )( Display *, int, int * );
	int attrib[] = {
		GLX_RGBA,
		GLX_RED_SIZE, 4,
		GLX_GREEN_SIZE, 4,
		GLX_BLUE_SIZE, 4,
		GLX_DOUBLEBUFFER,
		GLX_DEPTH_SIZE, 1,
		GLX_STENCIL_SIZE, 1,
		None
	};
	Display *dpy;
	XVisualInfo *visinfo;

	SDL_ResetHint( SDL_HINT_VIDEO_X11_WINDOW_VISUALID );
	if ( Q_stricmp( SDL_GetCurrentVideoDriver(), "x11" ) ) {
		return qtrue;
	}
	if ( !libX11 ) {
		libX11 = dlopen( "libX11.so.6", RTLD_LAZY );
		if ( !libX11 ) {
			return qtrue;
		}
		pXOpenDisplay = dlsym( libX11, "XOpenDisplay" );
		pXCloseDisplay = dlsym( libX11, "XCloseDisplay" );
		pXFree = dlsym( libX11, "XFree" );
	}
	pglXChooseVisual = (XVisualInfo *( * )( Display *, int, int * ))SDL_GL_GetProcAddress( "glXChooseVisual" );
	if ( !pXOpenDisplay || !pXCloseDisplay || !pXFree || !pglXChooseVisual ) {
		return qtrue;
	}
	dpy = pXOpenDisplay( NULL );
	if ( !dpy ) {
		return qtrue;
	}
	attrib[2] = attrib[4] = attrib[6] = colorbits == 24 ? 8 : 4;
	attrib[9] = depthbits;
	attrib[11] = stencilbits;
	visinfo = pglXChooseVisual( dpy, DefaultScreen( dpy ), attrib );
	if ( visinfo ) {
		SDL_SetHint( SDL_HINT_VIDEO_X11_WINDOW_VISUALID, va( "0x%lx", (unsigned long)visinfo->visualid ) );
		pXFree( visinfo );
	}
	pXCloseDisplay( dpy );
	return visinfo != NULL;
}
#endif

/*
** GLW_SetMode
**
** Opens the window and creates the context. Tries the requested colour,
** depth and stencil sizes first, then smaller ones, in the order the X11
** code did.
*/
static rserr_t GLW_SetMode( int mode, qboolean fullscreen ) {
	int colorbits, depthbits, stencilbits;
	int tcolorbits, tdepthbits, tstencilbits;
	SDL_WindowFlags flags;
	const char *glstring;
	int i;

	ri.Printf( PRINT_ALL, "Initializing OpenGL display\n" );
	ri.Printf( PRINT_ALL, "...setting mode %d:", mode );
	if ( !R_GetModeInfo( &glConfig.vidWidth, &glConfig.vidHeight, &glConfig.windowAspect, mode ) ) {
		ri.Printf( PRINT_ALL, " invalid mode\n" );
		return RSERR_INVALID_MODE;
	}
	ri.Printf( PRINT_ALL, " %d %d\n", glConfig.vidWidth, glConfig.vidHeight );

#ifdef USE_VULKAN
	if ( qgl_vulkan ) {
		return GLW_SetModeVulkan( fullscreen );
	}
#endif

	colorbits = r_colorbits->value ? r_colorbits->value : 24;
	depthbits = r_depthbits->value ? r_depthbits->value : 24;
	stencilbits = r_stencilbits->value;

	flags = SDL_WINDOW_OPENGL | SDL_WINDOW_HIDDEN;
	if ( fullscreen ) {
		flags |= SDL_WINDOW_FULLSCREEN;
	}

	for ( i = 0; i < 16; i++ ) {
		// 0 - default, 1 - minus stencil, 2 - minus depth, 3 - minus colour;
		// every fourth pass lowers one of them for good
		if ( ( i % 4 ) == 0 && i ) {
			switch ( i / 4 ) {
			case 2:
				if ( colorbits == 24 )
					colorbits = 16;
				break;
			case 1:
				if ( depthbits == 24 )
					depthbits = 16;
				else if ( depthbits == 16 )
					depthbits = 8;
				// fall through, as the X11 code did
			case 3:
				if ( stencilbits == 24 )
					stencilbits = 16;
				else if ( stencilbits == 16 )
					stencilbits = 8;
			}
		}
		tcolorbits = colorbits;
		tdepthbits = depthbits;
		tstencilbits = stencilbits;
		if ( ( i % 4 ) == 3 && tcolorbits == 24 ) {
			tcolorbits = 16;
		}
		if ( ( i % 4 ) == 2 ) {
			if ( tdepthbits == 24 )
				tdepthbits = 16;
			else if ( tdepthbits == 16 )
				tdepthbits = 8;
		}
		if ( ( i % 4 ) == 1 ) {
			if ( tstencilbits == 24 )
				tstencilbits = 16;
			else if ( tstencilbits == 16 )
				tstencilbits = 8;
			else
				tstencilbits = 0;
		}

#ifdef HAVE_GLX_HEADERS
		if ( !GLW_ChooseX11Visual( tcolorbits, tdepthbits, tstencilbits ) ) {
			continue;
		}
#endif
		SDL_GL_ResetAttributes();
		SDL_GL_SetAttribute( SDL_GL_RED_SIZE, tcolorbits == 24 ? 8 : 4 );
		SDL_GL_SetAttribute( SDL_GL_GREEN_SIZE, tcolorbits == 24 ? 8 : 4 );
		SDL_GL_SetAttribute( SDL_GL_BLUE_SIZE, tcolorbits == 24 ? 8 : 4 );
		SDL_GL_SetAttribute( SDL_GL_DEPTH_SIZE, tdepthbits );
		SDL_GL_SetAttribute( SDL_GL_STENCIL_SIZE, tstencilbits );
		SDL_GL_SetAttribute( SDL_GL_DOUBLEBUFFER, 1 );

		sdl_window = SDL_CreateWindow( WINDOW_TITLE, glConfig.vidWidth, glConfig.vidHeight, flags );
		if ( !sdl_window ) {
			continue;
		}
		sdl_context = SDL_GL_CreateContext( sdl_window );
		if ( !sdl_context ) {
			SDL_DestroyWindow( sdl_window );
			sdl_window = NULL;
			continue;
		}
		ri.Printf( PRINT_ALL, "Using %d/%d/%d Color bits, %d depth, %d stencil display.\n",
			tcolorbits == 24 ? 8 : 4, tcolorbits == 24 ? 8 : 4, tcolorbits == 24 ? 8 : 4,
			tdepthbits, tstencilbits );
		glConfig.colorBits = tcolorbits;
		glConfig.depthBits = tdepthbits;
		glConfig.stencilBits = tstencilbits;
		break;
	}
	if ( !sdl_window ) {
		ri.Printf( PRINT_ALL, "Couldn't get a visual: %s\n", SDL_GetError() );
		return RSERR_INVALID_MODE;
	}

	if ( fullscreen ) {
		// an exclusive mode of the size asked for, if the display has one;
		// otherwise SDL scales the window over the desktop
		SDL_DisplayMode closest;
		SDL_DisplayID display = SDL_GetDisplayForWindow( sdl_window );

		if ( SDL_GetClosestFullscreenDisplayMode( display, glConfig.vidWidth, glConfig.vidHeight,
				0.0f, false, &closest ) ) {
			SDL_SetWindowFullscreenMode( sdl_window, &closest );
			glConfig.displayFrequency = (int)closest.refresh_rate;
		}
	}
	// the renderer draws at vidWidth x vidHeight whatever the window is
	SDL_SetWindowResizable( sdl_window, false );
	SDL_ShowWindow( sdl_window );
	SDL_SyncWindow( sdl_window );
	SDL_GL_MakeCurrent( sdl_window, sdl_context );
	SDL_GL_SetSwapInterval( r_swapInterval->integer );
	r_swapInterval->modified = qfalse;
	glConfig.isFullscreen = fullscreen;

	glstring = (const char *)qglGetString( GL_RENDERER );
	ri.Printf( PRINT_ALL, "GL_RENDERER: %s\n", glstring );
	return RSERR_OK;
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
#ifdef USE_VULKAN
	if ( qgl_vulkan ) {
		return qvk_get_proc_address( name );
	}
#endif
	return (void *)SDL_GL_GetProcAddress( name );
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

	r_allowSoftwareGL = ri.Cvar_Get( "r_allowSoftwareGL", "0", CVAR_LATCH );
	r_previousglDriver = ri.Cvar_Get( "r_previousglDriver", "", CVAR_ROM );
#ifdef USE_VULKAN
	// -1: on when q3vk is a debug build
	r_vkValidation = ri.Cvar_Get( "r_vkValidation", "-1", CVAR_ARCHIVE | CVAR_LATCH );
#endif

	InitSig();

	// the UI may have changed r_glDriver; it can't change on the fly
	if ( *r_previousglDriver->string ) {
		ri.Cvar_Set( "r_glDriver", r_previousglDriver->string );
	}

	if ( !SDL_WasInit( SDL_INIT_VIDEO ) && !SDL_InitSubSystem( SDL_INIT_VIDEO ) ) {
		ri.Error( ERR_FATAL, "GLimp_Init() - SDL_Init(SDL_INIT_VIDEO) failed: %s\n", SDL_GetError() );
	}
	ri.Printf( PRINT_ALL, "SDL %d.%d.%d, video driver %s\n", SDL_VERSIONNUM_MAJOR( SDL_GetVersion() ),
		SDL_VERSIONNUM_MINOR( SDL_GetVersion() ), SDL_VERSIONNUM_MICRO( SDL_GetVersion() ),
		SDL_GetCurrentVideoDriver() );

	if ( !GLW_LoadOpenGL( r_glDriver->string ) ) {
		if ( Q_stricmp( r_glDriver->string, OPENGL_DRIVER_NAME ) && GLW_LoadOpenGL( OPENGL_DRIVER_NAME ) ) {
			ri.Cvar_Set( "r_glDriver", OPENGL_DRIVER_NAME );
			r_glDriver->modified = qfalse;
		} else {
			ri.Error( ERR_FATAL, "GLimp_Init() - could not load OpenGL subsystem\n" );
		}
	}

	// save it in case the UI stomps it
	ri.Cvar_Set( "r_previousglDriver", r_glDriver->string );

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
#ifdef USE_VULKAN
	if ( vk_up ) {
		qvk_shutdown();
		vk_up = qfalse;
	}
#endif
	if ( sdl_context ) {
		SDL_GL_DestroyContext( sdl_context );
		sdl_context = NULL;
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
#ifdef USE_VULKAN
	if ( vk_up ) {
		qvk_swap_buffers();
		if ( r_swapInterval->modified ) {
			qvk_set_swap_interval( r_swapInterval->integer );
			r_swapInterval->modified = qfalse;
		}
		return;
	}
#endif
	// don't flip if drawing to the front buffer
	if ( Q_stricmp( r_drawBuffer->string, "GL_FRONT" ) != 0 ) {
		SDL_GL_SwapWindow( sdl_window );
	}
	if ( r_swapInterval->modified ) {
		SDL_GL_SetSwapInterval( r_swapInterval->integer );
		r_swapInterval->modified = qfalse;
	}
	QGL_EnableLogging( (qboolean)r_logFile->integer );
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
