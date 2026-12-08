/* What both clients of a test binary (the Rust port and the renamed C
   oracle) call outside the client and outside qcommon (which the test
   binary gets from rust/qcommon): the platform layer, the server, the
   renderer, the botlib export table. Names unchanged.

   Everything observable is appended to one log (shim_log): printed text,
   renderer calls, sound DMA calls, packets, so a test runs one side, takes
   the log, runs the other and compares. */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <arpa/inet.h>
#include <math.h>
#include "client.h"
#include "snd_local.h"
#include "../game/botlib.h"

/* ---- the log ---- */

static char *shim_buf;
static int shim_len, shim_cap;
int shim_log_on = 1;

void shim_log( const char *s ) {
	int n;
	if ( !shim_log_on ) {
		return;
	}
	n = strlen( s );
	if ( shim_len + n + 1 > shim_cap ) {
		shim_cap = ( shim_len + n + 1 ) * 2 + 4096;
		shim_buf = realloc( shim_buf, shim_cap );
	}
	memcpy( shim_buf + shim_len, s, n + 1 );
	shim_len += n;
}

void shim_logf( const char *fmt, ... ) {
	char line[1024];
	va_list ap;
	va_start( ap, fmt );
	vsnprintf( line, sizeof( line ), fmt, ap );
	va_end( ap );
	shim_log( line );
}

int shim_log_length( void ) {
	return shim_len;
}

/* copies the log (at most size-1 bytes, terminated) and clears it */
int shim_take_log( char *buf, int size ) {
	int n = shim_len < size - 1 ? shim_len : size - 1;
	if ( size > 0 ) {
		if ( n > 0 ) {
			memcpy( buf, shim_buf, n );
		}
		buf[n] = 0;
	}
	shim_len = 0;
	return n;
}

static unsigned shim_hash( const void *data, int len ) {
	const unsigned char *p = data;
	unsigned h = 2166136261u;
	int i;
	if ( !data ) {
		return 0;
	}
	for ( i = 0; i < len; i++ ) {
		h = ( h ^ p[i] ) * 16777619u;
	}
	return h;
}

/* ---- the platform ---- */

int shim_msec;

int Sys_Milliseconds( void ) {
	return shim_msec;
}

void Sys_Print( const char *msg ) {
	shim_log( msg );
}

extern char com_errorMessage[];

void QDECL Sys_Error( const char *error, ... ) {
	va_list ap;
	va_start( ap, error );
	vfprintf( stderr, error, ap );
	va_end( ap );
	fputs( "\n", stderr );
	abort();
}

void Sys_Quit( void ) {
	fputs( "Sys_Quit\n", stderr );
	abort();
}

void Sys_Init( void ) { }
void Sys_ShowConsole( int level, qboolean quitOnClose ) { }

/* no events: Com_Milliseconds returns the time of the SE_NONE event */
sysEvent_t Sys_GetEvent( void ) {
	sysEvent_t ev;
	memset( &ev, 0, sizeof( ev ) );
	ev.evTime = shim_msec;
	return ev;
}

void Sys_SendPacket( int length, const void *data, netadr_t to ) {
	shim_logf( "[packet %d to %d %d.%d.%d.%d:%d hash %08x]\n", length, to.type, to.ip[0], to.ip[1],
		to.ip[2], to.ip[3], to.port, shim_hash( data, length ) );
}

/* inet_aton only: no name lookups in tests */
qboolean Sys_StringToAdr( const char *s, netadr_t *a ) {
	struct in_addr in;
	memset( a, 0, sizeof( *a ) );
	if ( !inet_aton( s, &in ) ) {
		return qfalse;
	}
	a->type = NA_IP;
	memcpy( a->ip, &in.s_addr, 4 );
	return qtrue;
}

int shim_lan_address = 0;
qboolean Sys_IsLANAddress( netadr_t adr ) {
	return shim_lan_address;
}
void Sys_ShowIP( void ) {
	shim_log( "[Sys_ShowIP]\n" );
}

void *Sys_LoadDll( const char *name, char *fqpath, intptr_t ( **entryPoint )( int, ... ),
	intptr_t ( *systemcalls )( intptr_t, ... ) ) {
	return NULL;
}
void Sys_UnloadDll( void *dllHandle ) { }

void Sys_BeginStreamedFile( fileHandle_t f, int readAhead ) {
	shim_logf( "[Sys_BeginStreamedFile %d %d]\n", f, readAhead );
}
void Sys_EndStreamedFile( fileHandle_t f ) {
	shim_logf( "[Sys_EndStreamedFile %d]\n", f );
}
int Sys_StreamedRead( void *buffer, int size, int count, fileHandle_t f ) {
	return FS_Read( buffer, size * count, f );
}
void Sys_StreamSeek( fileHandle_t f, int offset, int origin ) {
	FS_Seek( f, offset, origin );
}

char shim_clipboard[256];
char *Sys_GetClipboardData( void ) {
	char *data;
	if ( !shim_clipboard[0] ) {
		return NULL;
	}
	data = Z_Malloc( strlen( shim_clipboard ) + 1 );
	strcpy( data, shim_clipboard );
	return data;
}

qboolean Sys_LowPhysicalMemory( void ) {
	return qfalse;
}
void Sys_BeginProfiling( void ) { }

/* the C rounds with fistp (round to nearest even) */
void Sys_SnapVector( float *v ) {
	v[0] = rintf( v[0] );
	v[1] = rintf( v[1] );
	v[2] = rintf( v[2] );
}

/* unix/linux_common.c (the platform layer): plain memcpy/memset */
void Com_Memcpy( void *dest, const void *src, const size_t count ) {
	memcpy( dest, src, count );
}

void Com_Memset( void *dest, const int val, const size_t count ) {
	memset( dest, val, count );
}

void Snd_Memset( void *dest, const int val, const size_t count ) {
	memset( dest, val, count );
}

/* the file system's platform calls: no pk3 listing, plain directories */
void Sys_Mkdir( const char *path ) {
	char cmd[1024];
	snprintf( cmd, sizeof( cmd ), "mkdir -p '%s'", path );
	if ( system( cmd ) ) {
	}
}
char shim_basepath[256] = "/nonexistent";
char *Sys_DefaultCDPath( void ) {
	return "";
}
char *Sys_DefaultInstallPath( void ) {
	return shim_basepath;
}
char *Sys_DefaultHomePath( void ) {
	return NULL;
}
char **Sys_ListFiles( const char *directory, const char *extension, char *filter, int *numfiles,
	qboolean wantsubs ) {
	*numfiles = 0;
	return NULL;
}
void Sys_FreeFileList( char **list ) { }

/* sound DMA: the tests set dma themselves on each side */
int shim_dma_pos;
qboolean SNDDMA_Init( void ) {
	shim_log( "[SNDDMA_Init]\n" );
	return qtrue;
}
int SNDDMA_GetDMAPos( void ) {
	return shim_dma_pos;
}
void SNDDMA_Shutdown( void ) {
	shim_log( "[SNDDMA_Shutdown]\n" );
}
void SNDDMA_BeginPainting( void ) {
	shim_log( "[SNDDMA_BeginPainting]\n" );
}
void SNDDMA_Submit( void ) {
	shim_log( "[SNDDMA_Submit]\n" );
}

/* the input layer */
void IN_Init( void ) { shim_log( "[IN_Init]\n" ); }
void IN_Shutdown( void ) { shim_log( "[IN_Shutdown]\n" ); }
void IN_Frame( void ) { }
void IN_Activate( void ) { }

/* ---- the build ---- */

const int Q3_DEDICATED_BUILD = 0;
char cl_cdkey[34] = "                                ";

/* ---- the server ---- */

void SV_Init( void ) { }
void SV_Frame( int msec ) {
	shim_logf( "[SV_Frame %d]\n", msec );
}
void SV_Shutdown( char *finalmsg ) {
	shim_logf( "[SV_Shutdown %s]\n", finalmsg );
}
void SV_PacketEvent( netadr_t from, msg_t *msg ) { }
void SV_ShutdownGameProgs( void ) { }
qboolean SV_GameCommand( void ) {
	return qfalse;
}

/* the botlib's parser calls cl_cgame.c and cl_ui.c forward */
static int PC_AddGlobalDefine( char *string ) {
	shim_logf( "[PC_AddGlobalDefine %s]\n", string );
	return 1;
}
static int PC_LoadSourceHandle( const char *filename ) {
	shim_logf( "[PC_LoadSourceHandle %s]\n", filename );
	return 7;
}
static int PC_FreeSourceHandle( int handle ) {
	shim_logf( "[PC_FreeSourceHandle %d]\n", handle );
	return 1;
}
static int PC_ReadTokenHandle( int handle, pc_token_t *pc_token ) {
	shim_logf( "[PC_ReadTokenHandle %d]\n", handle );
	memset( pc_token, 0, sizeof( *pc_token ) );
	pc_token->type = 4;
	pc_token->intvalue = handle;
	strcpy( pc_token->string, "token" );
	return 1;
}
static int PC_SourceFileAndLine( int handle, char *filename, int *line ) {
	shim_logf( "[PC_SourceFileAndLine %d]\n", handle );
	strcpy( filename, "file.menu" );
	*line = 42;
	return 1;
}
static botlib_export_t shim_botlib;
botlib_export_t *botlib_export = &shim_botlib;

void shim_init_botlib( void ) {
	shim_botlib.PC_AddGlobalDefine = PC_AddGlobalDefine;
	shim_botlib.PC_LoadSourceHandle = PC_LoadSourceHandle;
	shim_botlib.PC_FreeSourceHandle = PC_FreeSourceHandle;
	shim_botlib.PC_ReadTokenHandle = PC_ReadTokenHandle;
	shim_botlib.PC_SourceFileAndLine = PC_SourceFileAndLine;
}

/* ---- the renderer: every call logged ---- */

glconfig_t glConfig;
int shim_register_next = 1;

static void R_Shutdown( qboolean destroyWindow ) {
	shim_logf( "[R_Shutdown %d]\n", destroyWindow );
}
static void R_BeginRegistration( glconfig_t *config ) {
	shim_log( "[R_BeginRegistration]\n" );
	*config = glConfig;
}
static qhandle_t R_RegisterModel( const char *name ) {
	shim_logf( "[R_RegisterModel %s]\n", name );
	return shim_register_next++;
}
static qhandle_t R_RegisterSkin( const char *name ) {
	shim_logf( "[R_RegisterSkin %s]\n", name );
	return shim_register_next++;
}
static qhandle_t R_RegisterShader( const char *name ) {
	shim_logf( "[R_RegisterShader %s]\n", name );
	return shim_register_next++;
}
static qhandle_t R_RegisterShaderNoMip( const char *name ) {
	shim_logf( "[R_RegisterShaderNoMip %s]\n", name );
	return shim_register_next++;
}
static void R_LoadWorld( const char *name ) {
	shim_logf( "[R_LoadWorld %s]\n", name );
}
static void R_SetWorldVisData( const byte *vis ) {
	shim_logf( "[R_SetWorldVisData %p]\n", (void *)vis );
}
static void R_EndRegistration( void ) {
	shim_log( "[R_EndRegistration]\n" );
}
static void R_ClearScene( void ) {
	shim_log( "[R_ClearScene]\n" );
}
static void R_AddRefEntityToScene( const refEntity_t *ent ) {
	shim_logf( "[R_AddRefEntityToScene %08x]\n", shim_hash( ent, sizeof( *ent ) ) );
}
static void R_AddPolyToScene( qhandle_t hShader, int numVerts, const polyVert_t *verts, int num ) {
	shim_logf( "[R_AddPolyToScene %d %d %d %08x]\n", hShader, numVerts, num,
		shim_hash( verts, numVerts * num * sizeof( *verts ) ) );
}
static int R_LightForPoint( vec3_t point, vec3_t ambientLight, vec3_t directedLight, vec3_t lightDir ) {
	shim_logf( "[R_LightForPoint %g %g %g]\n", point[0], point[1], point[2] );
	VectorSet( ambientLight, 1, 2, 3 );
	VectorSet( directedLight, 4, 5, 6 );
	VectorSet( lightDir, 0, 0, 1 );
	return 1;
}
static void R_AddLightToScene( const vec3_t org, float intensity, float r, float g, float b ) {
	shim_logf( "[R_AddLightToScene %g %g %g %g %g %g %g]\n", org[0], org[1], org[2], intensity, r, g, b );
}
static void R_AddAdditiveLightToScene( const vec3_t org, float intensity, float r, float g, float b ) {
	shim_logf( "[R_AddAdditiveLightToScene %g %g %g %g %g %g %g]\n", org[0], org[1], org[2], intensity, r,
		g, b );
}
static void R_RenderScene( const refdef_t *fd ) {
	shim_logf( "[R_RenderScene %08x]\n", shim_hash( fd, sizeof( *fd ) ) );
}
static void R_SetColor( const float *rgba ) {
	if ( rgba ) {
		shim_logf( "[R_SetColor %.9g %.9g %.9g %.9g]\n", rgba[0], rgba[1], rgba[2], rgba[3] );
	} else {
		shim_log( "[R_SetColor NULL]\n" );
	}
}
static void R_DrawStretchPic( float x, float y, float w, float h, float s1, float t1, float s2, float t2,
	qhandle_t hShader ) {
	shim_logf( "[R_DrawStretchPic %.9g %.9g %.9g %.9g %.9g %.9g %.9g %.9g %d]\n", x, y, w, h, s1, t1, s2, t2,
		hShader );
}
static void R_DrawStretchRaw( int x, int y, int w, int h, int cols, int rows, const byte *data, int client,
	qboolean dirty ) {
	shim_logf( "[R_DrawStretchRaw %d %d %d %d %d %d %08x %d %d]\n", x, y, w, h, cols, rows,
		shim_hash( data, cols * rows * 4 ), client, dirty );
}
static void R_UploadCinematic( int w, int h, int cols, int rows, const byte *data, int client,
	qboolean dirty ) {
	shim_logf( "[R_UploadCinematic %d %d %d %d %08x %d %d]\n", w, h, cols, rows,
		shim_hash( data, cols * rows * 4 ), client, dirty );
}
static void R_BeginFrame( stereoFrame_t stereoFrame ) {
	shim_logf( "[R_BeginFrame %d]\n", stereoFrame );
}
static void R_EndFrame( int *frontEndMsec, int *backEndMsec ) {
	shim_log( "[R_EndFrame]\n" );
	if ( frontEndMsec ) {
		*frontEndMsec = 3;
	}
	if ( backEndMsec ) {
		*backEndMsec = 4;
	}
}
static int R_MarkFragments( int numPoints, const vec3_t *points, const vec3_t projection, int maxPoints,
	vec3_t pointBuffer, int maxFragments, markFragment_t *fragmentBuffer ) {
	shim_logf( "[R_MarkFragments %d %d %d]\n", numPoints, maxPoints, maxFragments );
	return 0;
}
static int R_LerpTag( orientation_t *tag, qhandle_t model, int startFrame, int endFrame, float frac,
	const char *tagName ) {
	shim_logf( "[R_LerpTag %d %d %d %g %s]\n", model, startFrame, endFrame, frac, tagName );
	memset( tag, 0, sizeof( *tag ) );
	tag->origin[0] = frac;
	return 1;
}
static void R_ModelBounds( qhandle_t model, vec3_t mins, vec3_t maxs ) {
	shim_logf( "[R_ModelBounds %d]\n", model );
	VectorSet( mins, -1, -2, -3 );
	VectorSet( maxs, 1, 2, 3 );
}
static void R_RegisterFont( const char *fontName, int pointSize, fontInfo_t *font ) {
	shim_logf( "[R_RegisterFont %s %d]\n", fontName, pointSize );
	memset( font, 0, sizeof( *font ) );
	font->glyphScale = pointSize;
	Q_strncpyz( font->name, fontName, sizeof( font->name ) );
}
static void R_RemapShader( const char *oldShader, const char *newShader, const char *offsetTime ) {
	shim_logf( "[R_RemapShader %s %s %s]\n", oldShader, newShader, offsetTime );
}
static qboolean R_GetEntityToken( char *buffer, int size ) {
	shim_logf( "[R_GetEntityToken %d]\n", size );
	Q_strncpyz( buffer, "{", size );
	return qtrue;
}
static qboolean R_inPVS( const vec3_t p1, const vec3_t p2 ) {
	shim_logf( "[R_inPVS %g %g]\n", p1[0], p2[0] );
	return qtrue;
}

static refexport_t shim_re = {
	R_Shutdown, R_BeginRegistration, R_RegisterModel, R_RegisterSkin, R_RegisterShader,
	R_RegisterShaderNoMip, R_LoadWorld, R_SetWorldVisData, R_EndRegistration, R_ClearScene,
	R_AddRefEntityToScene, R_AddPolyToScene, R_LightForPoint, R_AddLightToScene,
	R_AddAdditiveLightToScene, R_RenderScene, R_SetColor, R_DrawStretchPic, R_DrawStretchRaw,
	R_UploadCinematic, R_BeginFrame, R_EndFrame, R_MarkFragments, R_LerpTag, R_ModelBounds,
	R_RegisterFont, R_RemapShader, R_GetEntityToken, R_inPVS,
};

refimport_t shim_ri;

refexport_t *GetRefAPI( int apiVersion, refimport_t *rimp ) {
	shim_logf( "[GetRefAPI %d]\n", apiVersion );
	shim_ri = *rimp;
	return &shim_re;
}

/* the logging table, for a test to put in re on both sides */
void shim_get_re( refexport_t *out ) {
	*out = shim_re;
}
