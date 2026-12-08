/* The test side of the renderer's interfaces, shared by the C renderer
   (the oracle, names prefixed ref_) and the Rust port (q3renderer) in one
   test binary:

   - a recording qgl: every qgl* pointer (and its ref_qgl* twin) points at a
     recorder that appends one line per call to the current side's log:
     the arguments (floats as hex bits, so the comparison is bit for bit)
     and, for pointers, the data they point at (texture uploads, matrices,
     clip planes, and at draw time the vertex array elements the indexes
     reference, as 64-bit FNV-1a hashes). The GL client state (array
     pointers and enables per texture unit) is kept per side.
   - GLimp_* (for the Rust side) and ref_GLimp_* (for the C): fill the
     side's glConfig from test_gl_cfg and set its extension pointers.
   - the refimport_t both renderers get (test_import): prints, errors (a
     longjmp back to test_guard), a per-side hunk, temp memory and Z_Malloc,
     per-side cvar and command tables, and a file system served by
     callbacks the Rust test installs (the pak files).
   - the engine functions the renderers call directly (Com_Printf,
     Com_Error, Com_Memcpy, Com_Memset, CM_ClusterPVS,
     Sys_LowPhysicalMemory).

   rec_side says whose call it is: 0 the Rust port, 1 the C oracle.

   Part of the GPL Quake III Arena source port, GPLv2 or later. */
#include <setjmp.h>
#include <stdint.h>
#include "tr_local.h"

/* ------------------------------------------------------------------ */
/* logs */

typedef struct {
	char *p;
	size_t n, cap;
} buf_t;

int rec_side;
int test_echo;			/* also print every log line to stderr */
static buf_t logs[2];

static void put( const char *s, size_t n ) {
	buf_t *b = &logs[rec_side & 1];
	if ( b->n + n + 1 > b->cap ) {
		size_t c = b->cap ? b->cap * 2 : 1 << 20;
		while ( c < b->n + n + 1 ) {
			c *= 2;
		}
		b->p = realloc( b->p, c );
		if ( !b->p ) {
			fprintf( stderr, "support.c: out of memory for the log\n" );
			abort();
		}
		b->cap = c;
	}
	memcpy( b->p + b->n, s, n );
	b->n += n;
	b->p[b->n] = 0;
}

/* one log line */
static void L( const char *fmt, ... ) {
	char tmp[4096];
	va_list ap;
	int n;

	va_start( ap, fmt );
	n = vsnprintf( tmp, sizeof( tmp ), fmt, ap );
	va_end( ap );
	if ( n < 0 ) {
		n = 0;
	}
	if ( n >= (int)sizeof( tmp ) ) {
		char *big = malloc( n + 1 );
		va_start( ap, fmt );
		vsnprintf( big, n + 1, fmt, ap );
		va_end( ap );
		put( big, n );
		if ( test_echo ) {
			fprintf( stderr, "[%d] %s\n", rec_side, big );
		}
		free( big );
	} else {
		put( tmp, n );
		if ( test_echo ) {
			fprintf( stderr, "[%d] %s\n", rec_side, tmp );
		}
	}
	put( "\n", 1 );
}

const char *test_log( int side, size_t *len ) {
	buf_t *b = &logs[side & 1];
	*len = b->n;
	return b->p ? b->p : "";
}

void test_log_clear( int side ) {
	buf_t *b = &logs[side & 1];
	b->n = 0;
	if ( b->p ) {
		b->p[0] = 0;
	}
	/* a big log once is no reason to keep its memory */
	if ( b->cap > ( 64u << 20 ) ) {
		free( b->p );
		b->p = NULL;
		b->cap = 0;
	}
}

/* append a line from the test itself (markers) */
void test_log_note( const char *s ) {
	L( "# %s", s );
}

static uint64_t fnv( uint64_t h, const void *p, size_t n ) {
	const unsigned char *c = p;
	size_t i;
	for ( i = 0; i < n; i++ ) {
		h ^= c[i];
		h *= 0x100000001b3ULL;
	}
	return h;
}
#define FNV0 0xcbf29ce484222325ULL

uint64_t test_hash( const void *p, size_t n ) {
	return fnv( FNV0, p, n );
}

static unsigned F( float f ) {
	union { float f; unsigned u; } u;
	u.f = f;
	return u.u;
}

static unsigned long long D( double d ) {
	union { double d; unsigned long long u; } u;
	u.d = d;
	return u.u;
}

/* ------------------------------------------------------------------ */
/* the GL configuration GLimp_Init reports */

typedef struct {
	int width, height;
	int colorBits, depthBits, stencilBits;
	int maxTextureSize;		/* what glGetIntegerv(GL_MAX_TEXTURE_SIZE) answers */
	int maxActiveTextures;
	int multitexture;		/* qglActiveTextureARB & co. set */
	int compiledVertexArrays;	/* qglLockArraysEXT & co. set */
	int textureEnvAdd;
	int deviceSupportsGamma;
	int textureCompression;
	int driverType;
	int hardwareType;
	int stereo;
	int fullscreen;
	int displayFrequency;
	float windowAspect;
	char renderer[256], vendor[256], version[256], extensions[1024];
} test_glconfig_t;

test_glconfig_t test_gl_cfg;

void test_gl_default( void ) {
	memset( &test_gl_cfg, 0, sizeof( test_gl_cfg ) );
	test_gl_cfg.width = 640;
	test_gl_cfg.height = 480;
	test_gl_cfg.colorBits = 32;
	test_gl_cfg.depthBits = 24;
	test_gl_cfg.stencilBits = 8;
	test_gl_cfg.maxTextureSize = 2048;
	test_gl_cfg.maxActiveTextures = 2;
	test_gl_cfg.multitexture = 1;
	test_gl_cfg.compiledVertexArrays = 1;
	test_gl_cfg.textureEnvAdd = 1;
	test_gl_cfg.deviceSupportsGamma = 0;
	test_gl_cfg.textureCompression = TC_NONE;
	test_gl_cfg.driverType = GLDRV_ICD;
	test_gl_cfg.hardwareType = GLHW_GENERIC;
	test_gl_cfg.displayFrequency = 60;
	test_gl_cfg.windowAspect = 1.0f;
	strcpy( test_gl_cfg.renderer, "Test Recorder" );
	strcpy( test_gl_cfg.vendor, "q3ref-renderer" );
	strcpy( test_gl_cfg.version, "1.1 test" );
	strcpy( test_gl_cfg.extensions, "GL_ARB_multitexture GL_EXT_compiled_vertex_array GL_EXT_texture_env_add" );
}

/* ------------------------------------------------------------------ */
/* the recording qgl */

typedef struct {
	int enabled;
	GLint size;
	GLenum type;
	GLsizei stride;
	const void *ptr;
} arr_t;

#define MAX_UNITS 8
typedef struct {
	arr_t vertex, color, normal, tex[MAX_UNITS];
	int clientUnit;
} glside_t;

static glside_t gls[2];
#define GS ( gls[rec_side & 1] )

static int typesize( GLenum t ) {
	switch ( t ) {
	case GL_BYTE: case GL_UNSIGNED_BYTE: return 1;
	case GL_SHORT: case GL_UNSIGNED_SHORT: return 2;
	case GL_INT: case GL_UNSIGNED_INT: case GL_FLOAT: return 4;
	case GL_DOUBLE: return 8;
	default: return 0;
	}
}

static int components( GLenum f ) {
	switch ( f ) {
	case GL_RGBA: case GL_BGRA: return 4;
	case GL_RGB: case GL_BGR: return 3;
	case GL_LUMINANCE_ALPHA: return 2;
	case GL_LUMINANCE: case GL_ALPHA: case GL_RED: case GL_DEPTH_COMPONENT:
	case GL_STENCIL_INDEX: case GL_COLOR_INDEX: return 1;
	default: return 0;
	}
}

static arr_t *client_array( GLenum a ) {
	switch ( a ) {
	case GL_VERTEX_ARRAY: return &GS.vertex;
	case GL_COLOR_ARRAY: return &GS.color;
	case GL_NORMAL_ARRAY: return &GS.normal;
	case GL_TEXTURE_COORD_ARRAY: return &GS.tex[GS.clientUnit];
	default: return NULL;
	}
}

static uint64_t hash_index( const void *indices, GLenum type, int i ) {
	switch ( type ) {
	case GL_UNSIGNED_BYTE: return ( (const unsigned char *)indices )[i];
	case GL_UNSIGNED_SHORT: return ( (const unsigned short *)indices )[i];
	default: return ( (const unsigned int *)indices )[i];
	}
}

/* the elements of one enabled array the indexes reference, in index order */
static void log_array( char *out, size_t outsize, const char *name, const arr_t *a, const void *indices,
	GLenum itype, int count, int single ) {
	uint64_t h = FNV0;
	int i, esize, stride;

	if ( !a->enabled ) {
		out[0] = 0;
		return;
	}
	esize = a->size * typesize( a->type );
	stride = a->stride ? a->stride : esize;
	if ( !a->ptr ) {
		snprintf( out, outsize, " %s(%d,%x,%d)=NULL", name, a->size, a->type, a->stride );
		return;
	}
	for ( i = 0; i < count; i++ ) {
		uint64_t idx = indices ? hash_index( indices, itype, i ) : (uint64_t)single;
		h = fnv( h, (const char *)a->ptr + idx * stride, esize );
	}
	snprintf( out, outsize, " %s(%d,%x,%d)=%016llx", name, a->size, a->type, a->stride, (unsigned long long)h );
}

static void log_arrays( const char *head, const void *indices, GLenum itype, int count, int single ) {
	char v[96], c[96], n[96], t[MAX_UNITS][96];
	int i;

	log_array( v, sizeof( v ), "v", &GS.vertex, indices, itype, count, single );
	log_array( c, sizeof( c ), "c", &GS.color, indices, itype, count, single );
	log_array( n, sizeof( n ), "n", &GS.normal, indices, itype, count, single );
	for ( i = 0; i < MAX_UNITS; i++ ) {
		char name[8];
		snprintf( name, sizeof( name ), "t%d", i );
		log_array( t[i], sizeof( t[i] ), name, &GS.tex[i], indices, itype, count, single );
	}
	L( "%s%s%s%s%s%s%s%s%s%s%s", head, v, c, n, t[0], t[1], t[2], t[3], t[4], t[5], t[6], t[7] );
}

static void APIENTRY rec_ActiveTextureARB( GLenum texture ) { L( "ActiveTextureARB %x", texture ); }
static void APIENTRY rec_AlphaFunc( GLenum func, GLclampf ref ) { L( "AlphaFunc %x %08x", func, F( ref ) ); }
static void APIENTRY rec_ArrayElement( GLint i ) {
	char head[64];
	snprintf( head, sizeof( head ), "ArrayElement %d", i );
	log_arrays( head, NULL, 0, 1, i );
}
static void APIENTRY rec_Begin( GLenum mode ) { L( "Begin %x", mode ); }
static void APIENTRY rec_BindTexture( GLenum target, GLuint texture ) { L( "BindTexture %x %u", target, texture ); }
static void APIENTRY rec_BlendFunc( GLenum s, GLenum d ) { L( "BlendFunc %x %x", s, d ); }
static void APIENTRY rec_CallList( GLuint list ) { L( "CallList %u", list ); }
static void APIENTRY rec_Clear( GLbitfield mask ) { L( "Clear %x", mask ); }
static void APIENTRY rec_ClearColor( GLclampf r, GLclampf g, GLclampf b, GLclampf a ) {
	L( "ClearColor %08x %08x %08x %08x", F( r ), F( g ), F( b ), F( a ) );
}
static void APIENTRY rec_ClearDepth( GLclampd d ) { L( "ClearDepth %016llx", D( d ) ); }
static void APIENTRY rec_ClearStencil( GLint s ) { L( "ClearStencil %d", s ); }
static void APIENTRY rec_ClientActiveTextureARB( GLenum texture ) {
	int u = (int)texture - GL_TEXTURE0_ARB;
	L( "ClientActiveTextureARB %x", texture );
	if ( u < 0 || u >= MAX_UNITS ) {
		u = 0;
	}
	GS.clientUnit = u;
}
static void APIENTRY rec_ClipPlane( GLenum plane, const GLdouble *e ) {
	L( "ClipPlane %x %016llx %016llx %016llx %016llx", plane, D( e[0] ), D( e[1] ), D( e[2] ), D( e[3] ) );
}
static void APIENTRY rec_Color3f( GLfloat r, GLfloat g, GLfloat b ) { L( "Color3f %08x %08x %08x", F( r ), F( g ), F( b ) ); }
static void APIENTRY rec_Color4f( GLfloat r, GLfloat g, GLfloat b, GLfloat a ) {
	L( "Color4f %08x %08x %08x %08x", F( r ), F( g ), F( b ), F( a ) );
}
static void APIENTRY rec_Color4ubv( const GLubyte *v ) { L( "Color4ubv %02x%02x%02x%02x", v[0], v[1], v[2], v[3] ); }
static void APIENTRY rec_ColorMask( GLboolean r, GLboolean g, GLboolean b, GLboolean a ) { L( "ColorMask %d %d %d %d", r, g, b, a ); }
static void set_pointer( arr_t *a, const char *name, GLint size, GLenum type, GLsizei stride, const GLvoid *p ) {
	/* the address itself differs between the sides; whether it is NULL does not */
	L( "%sPointer %d %x %d %s", name, size, type, stride, p ? "p" : "NULL" );
	a->size = size;
	a->type = type;
	a->stride = stride;
	a->ptr = p;
}
static void APIENTRY rec_ColorPointer( GLint size, GLenum type, GLsizei stride, const GLvoid *p ) {
	set_pointer( &GS.color, "Color", size, type, stride, p );
}
static void APIENTRY rec_CullFace( GLenum mode ) { L( "CullFace %x", mode ); }
static void APIENTRY rec_DeleteTextures( GLsizei n, const GLuint *t ) {
	char buf[4096];
	int i, o = 0;
	for ( i = 0; i < n && o < (int)sizeof( buf ) - 16; i++ ) {
		o += snprintf( buf + o, sizeof( buf ) - o, " %u", t[i] );
	}
	L( "DeleteTextures %d%s h=%016llx", n, buf, (unsigned long long)test_hash( t, n * sizeof( *t ) ) );
}
static void APIENTRY rec_DepthFunc( GLenum f ) { L( "DepthFunc %x", f ); }
static void APIENTRY rec_DepthMask( GLboolean f ) { L( "DepthMask %d", f ); }
static void APIENTRY rec_DepthRange( GLclampd n, GLclampd f ) { L( "DepthRange %016llx %016llx", D( n ), D( f ) ); }
static void APIENTRY rec_Disable( GLenum cap ) { L( "Disable %x", cap ); }
static void APIENTRY rec_DisableClientState( GLenum array ) {
	arr_t *a = client_array( array );
	L( "DisableClientState %x", array );
	if ( a ) {
		a->enabled = 0;
	}
}
static void APIENTRY rec_DrawBuffer( GLenum mode ) { L( "DrawBuffer %x", mode ); }
static void APIENTRY rec_DrawElements( GLenum mode, GLsizei count, GLenum type, const GLvoid *indices ) {
	char head[128];
	snprintf( head, sizeof( head ), "DrawElements %x %d %x i=%016llx", mode, count, type,
		(unsigned long long)test_hash( indices, count * typesize( type ) ) );
	log_arrays( head, indices, type, count, 0 );
}
static void APIENTRY rec_Enable( GLenum cap ) { L( "Enable %x", cap ); }
static void APIENTRY rec_EnableClientState( GLenum array ) {
	arr_t *a = client_array( array );
	L( "EnableClientState %x", array );
	if ( a ) {
		a->enabled = 1;
	}
}
static void APIENTRY rec_End( void ) { L( "End" ); }
static void APIENTRY rec_Finish( void ) { L( "Finish" ); }
/* test_gl_error: what the next glGetError answers (then GL_NO_ERROR) */
int test_gl_error;
static GLenum APIENTRY rec_GetError( void ) {
	GLenum e = test_gl_error;
	test_gl_error = 0;
	L( "GetError" );
	return e;
}
static void APIENTRY rec_GetIntegerv( GLenum pname, GLint *params ) {
	L( "GetIntegerv %x", pname );
	switch ( pname ) {
	case GL_MAX_TEXTURE_SIZE: *params = test_gl_cfg.maxTextureSize; break;
	case GL_MAX_ACTIVE_TEXTURES_ARB: *params = test_gl_cfg.maxActiveTextures; break;
	default: *params = 0; break;
	}
}
static void APIENTRY rec_LineWidth( GLfloat w ) { L( "LineWidth %08x", F( w ) ); }
static void APIENTRY rec_LoadIdentity( void ) { L( "LoadIdentity" ); }
static void APIENTRY rec_LoadMatrixf( const GLfloat *m ) {
	L( "LoadMatrixf %08x %08x %08x %08x %08x %08x %08x %08x %08x %08x %08x %08x %08x %08x %08x %08x",
		F( m[0] ), F( m[1] ), F( m[2] ), F( m[3] ), F( m[4] ), F( m[5] ), F( m[6] ), F( m[7] ),
		F( m[8] ), F( m[9] ), F( m[10] ), F( m[11] ), F( m[12] ), F( m[13] ), F( m[14] ), F( m[15] ) );
}
static void APIENTRY rec_LockArraysEXT( GLint first, GLint count ) { L( "LockArraysEXT %d %d", first, count ); }
static void APIENTRY rec_MatrixMode( GLenum mode ) { L( "MatrixMode %x", mode ); }
static void APIENTRY rec_MultiTexCoord2fARB( GLenum t, GLfloat s, GLfloat tt ) {
	L( "MultiTexCoord2fARB %x %08x %08x", t, F( s ), F( tt ) );
}
static void APIENTRY rec_Ortho( GLdouble l, GLdouble r, GLdouble b, GLdouble t, GLdouble n, GLdouble f ) {
	L( "Ortho %016llx %016llx %016llx %016llx %016llx %016llx", D( l ), D( r ), D( b ), D( t ), D( n ), D( f ) );
}
static void APIENTRY rec_PolygonMode( GLenum face, GLenum mode ) { L( "PolygonMode %x %x", face, mode ); }
static void APIENTRY rec_PolygonOffset( GLfloat f, GLfloat u ) { L( "PolygonOffset %08x %08x", F( f ), F( u ) ); }
static void APIENTRY rec_PopMatrix( void ) { L( "PopMatrix" ); }
static void APIENTRY rec_PushMatrix( void ) { L( "PushMatrix" ); }
float test_read_depth = -1;
static void APIENTRY rec_ReadPixels( GLint x, GLint y, GLsizei w, GLsizei h, GLenum format, GLenum type, GLvoid *pixels ) {
	size_t i, n = (size_t)w * h * components( format );
	L( "ReadPixels %d %d %d %d %x %x", x, y, w, h, format, type );
	if ( !pixels ) {
		return;
	}
	/* a fixed picture: bytes from their position, depths spread over [0,1]
	   (or all test_read_depth, when that is not negative) */
	if ( type == GL_FLOAT ) {
		float *f = pixels;
		for ( i = 0; i < n; i++ ) {
			f[i] = test_read_depth >= 0 ? test_read_depth : (float)( ( x * 31 + y * 17 + (int)i * 7 ) % 101 ) / 100.0f;
		}
	} else {
		unsigned char *b = pixels;
		n *= typesize( type ) ? typesize( type ) : 1;
		for ( i = 0; i < n; i++ ) {
			b[i] = (unsigned char)( i * 131 + x * 7 + y * 13 );
		}
	}
}
static void APIENTRY rec_Scissor( GLint x, GLint y, GLsizei w, GLsizei h ) { L( "Scissor %d %d %d %d", x, y, w, h ); }
static void APIENTRY rec_ShadeModel( GLenum mode ) { L( "ShadeModel %x", mode ); }
static void APIENTRY rec_StencilFunc( GLenum func, GLint ref, GLuint mask ) { L( "StencilFunc %x %d %x", func, ref, mask ); }
static void APIENTRY rec_StencilMask( GLuint mask ) { L( "StencilMask %x", mask ); }
static void APIENTRY rec_StencilOp( GLenum a, GLenum b, GLenum c ) { L( "StencilOp %x %x %x", a, b, c ); }
static void APIENTRY rec_TexCoord2f( GLfloat s, GLfloat t ) { L( "TexCoord2f %08x %08x", F( s ), F( t ) ); }
static void APIENTRY rec_TexCoord2fv( const GLfloat *v ) { L( "TexCoord2fv %08x %08x", F( v[0] ), F( v[1] ) ); }
static void APIENTRY rec_TexCoordPointer( GLint size, GLenum type, GLsizei stride, const GLvoid *p ) {
	char name[32];
	snprintf( name, sizeof( name ), "TexCoord[%d]", GS.clientUnit );
	set_pointer( &GS.tex[GS.clientUnit], name, size, type, stride, p );
}
static void APIENTRY rec_TexEnvf( GLenum target, GLenum pname, GLfloat param ) {
	L( "TexEnvf %x %x %08x", target, pname, F( param ) );
}
static void APIENTRY rec_TexImage2D( GLenum target, GLint level, GLint internalformat, GLsizei w, GLsizei h,
	GLint border, GLenum format, GLenum type, const GLvoid *pixels ) {
	size_t n = (size_t)w * h * components( format ) * typesize( type );
	L( "TexImage2D %x %d %x %d %d %d %x %x n=%zu h=%016llx", target, level, internalformat, w, h, border, format, type,
		n, pixels ? (unsigned long long)test_hash( pixels, n ) : 0ULL );
}
static void APIENTRY rec_TexParameterf( GLenum target, GLenum pname, GLfloat param ) {
	L( "TexParameterf %x %x %08x", target, pname, F( param ) );
}
static void APIENTRY rec_TexParameterfv( GLenum target, GLenum pname, const GLfloat *p ) {
	if ( pname == GL_TEXTURE_BORDER_COLOR ) {
		L( "TexParameterfv %x %x %08x %08x %08x %08x", target, pname, F( p[0] ), F( p[1] ), F( p[2] ), F( p[3] ) );
	} else {
		L( "TexParameterfv %x %x %08x", target, pname, F( p[0] ) );
	}
}
static void APIENTRY rec_TexSubImage2D( GLenum target, GLint level, GLint xo, GLint yo, GLsizei w, GLsizei h,
	GLenum format, GLenum type, const GLvoid *pixels ) {
	size_t n = (size_t)w * h * components( format ) * typesize( type );
	L( "TexSubImage2D %x %d %d %d %d %d %x %x n=%zu h=%016llx", target, level, xo, yo, w, h, format, type,
		n, pixels ? (unsigned long long)test_hash( pixels, n ) : 0ULL );
}
static void APIENTRY rec_Translatef( GLfloat x, GLfloat y, GLfloat z ) { L( "Translatef %08x %08x %08x", F( x ), F( y ), F( z ) ); }
static void APIENTRY rec_UnlockArraysEXT( void ) { L( "UnlockArraysEXT" ); }
static void APIENTRY rec_Vertex2f( GLfloat x, GLfloat y ) { L( "Vertex2f %08x %08x", F( x ), F( y ) ); }
static void APIENTRY rec_Vertex3f( GLfloat x, GLfloat y, GLfloat z ) { L( "Vertex3f %08x %08x %08x", F( x ), F( y ), F( z ) ); }
static void APIENTRY rec_Vertex3fv( const GLfloat *v ) { L( "Vertex3fv %08x %08x %08x", F( v[0] ), F( v[1] ), F( v[2] ) ); }
static void APIENTRY rec_VertexPointer( GLint size, GLenum type, GLsizei stride, const GLvoid *p ) {
	set_pointer( &GS.vertex, "Vertex", size, type, stride, p );
}
static void APIENTRY rec_Viewport( GLint x, GLint y, GLsizei w, GLsizei h ) { L( "Viewport %d %d %d %d", x, y, w, h ); }

/* both sides' pointers: qgl* for the Rust port (q3renderer only declares
   them), ref_qgl* for the C */
#define REC_QGL( ret, name, params ) \
	ret ( APIENTRY * qgl##name ) params = rec_##name; \
	ret ( APIENTRY * ref_qgl##name ) params = rec_##name;

REC_QGL( void, AlphaFunc, ( GLenum func, GLclampf ref ) )
REC_QGL( void, ArrayElement, ( GLint i ) )
REC_QGL( void, Begin, ( GLenum mode ) )
REC_QGL( void, BindTexture, ( GLenum target, GLuint texture ) )
REC_QGL( void, BlendFunc, ( GLenum sfactor, GLenum dfactor ) )
REC_QGL( void, CallList, ( GLuint list ) )
REC_QGL( void, Clear, ( GLbitfield mask ) )
REC_QGL( void, ClearColor, ( GLclampf red, GLclampf green, GLclampf blue, GLclampf alpha ) )
REC_QGL( void, ClearDepth, ( GLclampd depth ) )
REC_QGL( void, ClearStencil, ( GLint s ) )
REC_QGL( void, ClipPlane, ( GLenum plane, const GLdouble *equation ) )
REC_QGL( void, Color3f, ( GLfloat red, GLfloat green, GLfloat blue ) )
REC_QGL( void, Color4f, ( GLfloat red, GLfloat green, GLfloat blue, GLfloat alpha ) )
REC_QGL( void, Color4ubv, ( const GLubyte *v ) )
REC_QGL( void, ColorMask, ( GLboolean red, GLboolean green, GLboolean blue, GLboolean alpha ) )
REC_QGL( void, ColorPointer, ( GLint size, GLenum type, GLsizei stride, const GLvoid *pointer ) )
REC_QGL( void, CullFace, ( GLenum mode ) )
REC_QGL( void, DeleteTextures, ( GLsizei n, const GLuint *textures ) )
REC_QGL( void, DepthFunc, ( GLenum func ) )
REC_QGL( void, DepthMask, ( GLboolean flag ) )
REC_QGL( void, DepthRange, ( GLclampd zNear, GLclampd zFar ) )
REC_QGL( void, Disable, ( GLenum cap ) )
REC_QGL( void, DisableClientState, ( GLenum array ) )
REC_QGL( void, DrawBuffer, ( GLenum mode ) )
REC_QGL( void, DrawElements, ( GLenum mode, GLsizei count, GLenum type, const GLvoid *indices ) )
REC_QGL( void, Enable, ( GLenum cap ) )
REC_QGL( void, EnableClientState, ( GLenum array ) )
REC_QGL( void, End, ( void ) )
REC_QGL( void, Finish, ( void ) )
REC_QGL( GLenum, GetError, ( void ) )
REC_QGL( void, GetIntegerv, ( GLenum pname, GLint *params ) )
REC_QGL( void, LineWidth, ( GLfloat width ) )
REC_QGL( void, LoadIdentity, ( void ) )
REC_QGL( void, LoadMatrixf, ( const GLfloat *m ) )
REC_QGL( void, MatrixMode, ( GLenum mode ) )
REC_QGL( void, Ortho, ( GLdouble left, GLdouble right, GLdouble bottom, GLdouble top, GLdouble zNear, GLdouble zFar ) )
REC_QGL( void, PolygonMode, ( GLenum face, GLenum mode ) )
REC_QGL( void, PolygonOffset, ( GLfloat factor, GLfloat units ) )
REC_QGL( void, PopMatrix, ( void ) )
REC_QGL( void, PushMatrix, ( void ) )
REC_QGL( void, ReadPixels, ( GLint x, GLint y, GLsizei width, GLsizei height, GLenum format, GLenum type, GLvoid *pixels ) )
REC_QGL( void, Scissor, ( GLint x, GLint y, GLsizei width, GLsizei height ) )
REC_QGL( void, ShadeModel, ( GLenum mode ) )
REC_QGL( void, StencilFunc, ( GLenum func, GLint ref, GLuint mask ) )
REC_QGL( void, StencilMask, ( GLuint mask ) )
REC_QGL( void, StencilOp, ( GLenum fail, GLenum zfail, GLenum zpass ) )
REC_QGL( void, TexCoord2f, ( GLfloat s, GLfloat t ) )
REC_QGL( void, TexCoord2fv, ( const GLfloat *v ) )
REC_QGL( void, TexCoordPointer, ( GLint size, GLenum type, GLsizei stride, const GLvoid *pointer ) )
REC_QGL( void, TexEnvf, ( GLenum target, GLenum pname, GLfloat param ) )
REC_QGL( void, TexImage2D, ( GLenum target, GLint level, GLint internalformat, GLsizei width, GLsizei height, GLint border, GLenum format, GLenum type, const GLvoid *pixels ) )
REC_QGL( void, TexParameterf, ( GLenum target, GLenum pname, GLfloat param ) )
REC_QGL( void, TexParameterfv, ( GLenum target, GLenum pname, const GLfloat *params ) )
REC_QGL( void, TexSubImage2D, ( GLenum target, GLint level, GLint xoffset, GLint yoffset, GLsizei width, GLsizei height, GLenum format, GLenum type, const GLvoid *pixels ) )
REC_QGL( void, Translatef, ( GLfloat x, GLfloat y, GLfloat z ) )
REC_QGL( void, Vertex2f, ( GLfloat x, GLfloat y ) )
REC_QGL( void, Vertex3f, ( GLfloat x, GLfloat y, GLfloat z ) )
REC_QGL( void, Vertex3fv, ( const GLfloat *v ) )
REC_QGL( void, VertexPointer, ( GLint size, GLenum type, GLsizei stride, const GLvoid *pointer ) )
REC_QGL( void, Viewport, ( GLint x, GLint y, GLsizei width, GLsizei height ) )

/* the extension pointers: GLimp_Init sets them per test_gl_cfg. The Rust
   side's are defined here (q3sdl defines them in the game); the C's are
   tr_init.c's (ref_qgl*, common symbols). */
void ( APIENTRY * qglMultiTexCoord2fARB )( GLenum texture, GLfloat s, GLfloat t );
void ( APIENTRY * qglActiveTextureARB )( GLenum texture );
void ( APIENTRY * qglClientActiveTextureARB )( GLenum texture );
void ( APIENTRY * qglLockArraysEXT )( GLint, GLint );
void ( APIENTRY * qglUnlockArraysEXT )( void );
extern void ( APIENTRY * ref_qglMultiTexCoord2fARB )( GLenum texture, GLfloat s, GLfloat t );
extern void ( APIENTRY * ref_qglActiveTextureARB )( GLenum texture );
extern void ( APIENTRY * ref_qglClientActiveTextureARB )( GLenum texture );
extern void ( APIENTRY * ref_qglLockArraysEXT )( GLint, GLint );
extern void ( APIENTRY * ref_qglUnlockArraysEXT )( void );

/* ------------------------------------------------------------------ */
/* GLimp_* */

extern glconfig_t ref_glConfig;
extern glstate_t ref_glState;
static glconfig_t *rust_glConfig;
static glstate_t *rust_glState;

/* the Rust port's glConfig and glState (q3renderer's), for GLimp_Init and
   GLimp_Shutdown; a pointer so the oracle links without the port */
void test_set_rust_gl( glconfig_t *config, glstate_t *state ) {
	rust_glConfig = config;
	rust_glState = state;
}

static void glimp_init( glconfig_t *c ) {
	if ( !c ) {
		fprintf( stderr, "support.c: GLimp_Init on side %d without its glConfig (test_set_rust_gl)\n", rec_side );
		abort();
	}
	L( "GLimp_Init" );
	Q_strncpyz( c->renderer_string, test_gl_cfg.renderer, sizeof( c->renderer_string ) );
	Q_strncpyz( c->vendor_string, test_gl_cfg.vendor, sizeof( c->vendor_string ) );
	Q_strncpyz( c->version_string, test_gl_cfg.version, sizeof( c->version_string ) );
	Q_strncpyz( c->extensions_string, test_gl_cfg.extensions, sizeof( c->extensions_string ) );
	c->maxTextureSize = test_gl_cfg.maxTextureSize;
	c->maxActiveTextures = test_gl_cfg.multitexture ? test_gl_cfg.maxActiveTextures : 0;
	c->colorBits = test_gl_cfg.colorBits;
	c->depthBits = test_gl_cfg.depthBits;
	c->stencilBits = test_gl_cfg.stencilBits;
	c->driverType = test_gl_cfg.driverType;
	c->hardwareType = test_gl_cfg.hardwareType;
	c->deviceSupportsGamma = test_gl_cfg.deviceSupportsGamma;
	c->textureCompression = test_gl_cfg.textureCompression;
	c->textureEnvAddAvailable = test_gl_cfg.textureEnvAdd;
	c->vidWidth = test_gl_cfg.width;
	c->vidHeight = test_gl_cfg.height;
	c->windowAspect = test_gl_cfg.windowAspect;
	c->displayFrequency = test_gl_cfg.displayFrequency;
	c->isFullscreen = test_gl_cfg.fullscreen;
	c->stereoEnabled = test_gl_cfg.stereo;
	c->smpActive = qfalse;
}

void GLimp_Init( void ) {
	glimp_init( rust_glConfig );
	qglMultiTexCoord2fARB = test_gl_cfg.multitexture ? rec_MultiTexCoord2fARB : NULL;
	qglActiveTextureARB = test_gl_cfg.multitexture ? rec_ActiveTextureARB : NULL;
	qglClientActiveTextureARB = test_gl_cfg.multitexture ? rec_ClientActiveTextureARB : NULL;
	qglLockArraysEXT = test_gl_cfg.compiledVertexArrays ? rec_LockArraysEXT : NULL;
	qglUnlockArraysEXT = test_gl_cfg.compiledVertexArrays ? rec_UnlockArraysEXT : NULL;
}

void ref_GLimp_Init( void ) {
	glimp_init( &ref_glConfig );
	ref_qglMultiTexCoord2fARB = test_gl_cfg.multitexture ? rec_MultiTexCoord2fARB : NULL;
	ref_qglActiveTextureARB = test_gl_cfg.multitexture ? rec_ActiveTextureARB : NULL;
	ref_qglClientActiveTextureARB = test_gl_cfg.multitexture ? rec_ClientActiveTextureARB : NULL;
	ref_qglLockArraysEXT = test_gl_cfg.compiledVertexArrays ? rec_LockArraysEXT : NULL;
	ref_qglUnlockArraysEXT = test_gl_cfg.compiledVertexArrays ? rec_UnlockArraysEXT : NULL;
}

/* as sdl_glimp.c's: the window goes, glConfig and glState are cleared */
void GLimp_Shutdown( void ) {
	L( "GLimp_Shutdown" );
	if ( rust_glConfig ) {
		memset( rust_glConfig, 0, sizeof( *rust_glConfig ) );
	}
	if ( rust_glState ) {
		memset( rust_glState, 0, sizeof( *rust_glState ) );
	}
}
void ref_GLimp_Shutdown( void ) {
	L( "GLimp_Shutdown" );
	memset( &ref_glConfig, 0, sizeof( ref_glConfig ) );
	memset( &ref_glState, 0, sizeof( ref_glState ) );
}

static void glimp_endframe( void ) { L( "GLimp_EndFrame" ); }
void GLimp_EndFrame( void ) { glimp_endframe(); }
void ref_GLimp_EndFrame( void ) { glimp_endframe(); }

static void glimp_logcomment( char *comment ) { L( "GLimp_LogComment %s", comment ); }
void GLimp_LogComment( char *comment ) { glimp_logcomment( comment ); }
void ref_GLimp_LogComment( char *comment ) { glimp_logcomment( comment ); }

static void glimp_setgamma( unsigned char red[256], unsigned char green[256], unsigned char blue[256] ) {
	L( "GLimp_SetGamma %016llx %016llx %016llx", (unsigned long long)test_hash( red, 256 ),
		(unsigned long long)test_hash( green, 256 ), (unsigned long long)test_hash( blue, 256 ) );
}
void GLimp_SetGamma( unsigned char red[256], unsigned char green[256], unsigned char blue[256] ) {
	glimp_setgamma( red, green, blue );
}
void ref_GLimp_SetGamma( unsigned char red[256], unsigned char green[256], unsigned char blue[256] ) {
	glimp_setgamma( red, green, blue );
}

/* the render thread: with test_smp 0 (the default) the spawn fails, as
   with no thread support; with test_smp set it succeeds, and the "thread"
   runs in the caller: GLimp_WakeRenderer queues the commands and the next
   GLimp_FrontEndSleep runs the thread function over them (so the back end
   draws one frame later, while the front end fills the other buffer, as
   with a real thread) */
int test_smp;
static void ( *smpThread[2] )( void );
static void *smpWork[2];
static qboolean smp_spawn( int s, void ( *function )( void ) ) {
	L( "GLimp_SpawnRenderThread" );
	smpThread[s] = test_smp ? function : NULL;
	smpWork[s] = NULL;
	return test_smp ? qtrue : qfalse;
}
static void *smp_sleep( int s ) {
	void *d = smpWork[s];
	smpWork[s] = NULL;
	return d;
}
static void smp_frontsleep( int s ) {
	L( "GLimp_FrontEndSleep%s", smpWork[s] ? " (running the queued commands)" : "" );
	if ( smpWork[s] && smpThread[s] ) {
		smpThread[s]();
	}
}
static void smp_wake( int s, void *data ) {
	L( "GLimp_WakeRenderer%s", data ? "" : " NULL" );
	smpWork[s] = data;
}
qboolean GLimp_SpawnRenderThread( void ( *function )( void ) ) { return smp_spawn( 0, function ); }
qboolean ref_GLimp_SpawnRenderThread( void ( *function )( void ) ) { return smp_spawn( 1, function ); }
void *GLimp_RendererSleep( void ) { return smp_sleep( 0 ); }
void *ref_GLimp_RendererSleep( void ) { return smp_sleep( 1 ); }
void GLimp_FrontEndSleep( void ) { smp_frontsleep( 0 ); }
void ref_GLimp_FrontEndSleep( void ) { smp_frontsleep( 1 ); }
void GLimp_WakeRenderer( void *data ) { smp_wake( 0, data ); }
void ref_GLimp_WakeRenderer( void *data ) { smp_wake( 1, data ); }

/* ------------------------------------------------------------------ */
/* errors */

static jmp_buf *guard;
char test_error_msg[4096];
int test_error_level;

static void error_v( int level, const char *fmt, va_list ap ) {
	vsnprintf( test_error_msg, sizeof( test_error_msg ), fmt, ap );
	test_error_level = level;
	L( "ERROR %d %s", level, test_error_msg );
	if ( !guard ) {
		fprintf( stderr, "support.c: error outside test_guard (side %d): %s\n", rec_side, test_error_msg );
		abort();
	}
	longjmp( *guard, 1 );
}

/* runs fn(arg); 1 if it ended in ri.Error/Com_Error (longjmp), else 0 */
int test_guard( void ( *fn )( void * ), void *arg ) {
	jmp_buf jb;
	jmp_buf *volatile prev = guard;

	guard = &jb;
	if ( setjmp( jb ) ) {
		guard = prev;
		return 1;
	}
	fn( arg );
	guard = prev;
	return 0;
}

/* ------------------------------------------------------------------ */
/* the import table */

static void QDECL t_Printf( int level, const char *fmt, ... ) {
	char buf[32768];
	va_list ap;

	va_start( ap, fmt );
	vsnprintf( buf, sizeof( buf ), fmt, ap );
	va_end( ap );
	L( "P%d %s", level, buf );
}

static void QDECL t_Error( int level, const char *fmt, ... ) {
	va_list ap;
	va_start( ap, fmt );
	error_v( level, fmt, ap );
	va_end( ap );
}

static int ms[2];
static int t_Milliseconds( void ) {
	return ms[rec_side & 1] += 1;
}

/* the hunk: a bump allocator per side, zeroed, sizes rounded to 32 as
   common.c's Hunk_Alloc does */
#define HUNK_SIZE ( 256u << 20 )
static unsigned char *hunk[2];
static size_t hunkUsed[2];
size_t test_hunk_peak[2];

static void *t_Hunk_Alloc( int size, ha_pref pref ) {
	int s = rec_side & 1;
	int gap;
	void *p;

	if ( !hunk[s] ) {
		hunk[s] = malloc( HUNK_SIZE );
		if ( !hunk[s] ) {
			fprintf( stderr, "support.c: no memory for the hunk\n" );
			abort();
		}
	}
	size = ( size + 31 ) & ~31;
	// a zeroed gap after each block as large as the block (up to 1 MB):
	// where the C reads past a block (R_SetupEntityLightingGrid reads one
	// grid layer past lightGridData for an entity in the top layer), it
	// reads zeros, which the port's bound check treats the same way (a
	// sample in a wall)
	gap = size < ( 1 << 20 ) ? size : ( 1 << 20 );
	if ( size < 0 || hunkUsed[s] + size + gap > HUNK_SIZE ) {
		t_Error( ERR_DROP, "Hunk_Alloc failed on %i", size );
	}
	p = hunk[s] + hunkUsed[s];
	memset( (char *)p + size, 0, gap );
	hunkUsed[s] += size + gap;
	if ( hunkUsed[s] > test_hunk_peak[s] ) {
		test_hunk_peak[s] = hunkUsed[s];
	}
	memset( p, 0, size );
	return p;
}

void test_hunk_clear( int side ) {
	hunkUsed[side & 1] = 0;
}

/* where a side's hunk starts (NULL before its first Hunk_Alloc) */
unsigned char *test_hunk_base( int side ) {
	return hunk[side & 1];
}

size_t test_hunk_used( int side ) {
	return hunkUsed[side & 1];
}

int test_temp_live[2];
int test_malloc_live[2];
int test_files_live[2];

/* temp memory and file buffers are not cleared by the engine: a fixed
   fill, so reads of what was never written agree */
static void *t_Hunk_AllocateTempMemory( int size ) {
	void *p = malloc( size > 0 ? size : 1 );
	memset( p, 0xa5, size > 0 ? size : 1 );
	test_temp_live[rec_side & 1]++;
	return p;
}

static void t_Hunk_FreeTempMemory( void *block ) {
	test_temp_live[rec_side & 1]--;
	free( block );
}

/* Z_Malloc clears */
static void *t_Malloc( int bytes ) {
	test_malloc_live[rec_side & 1]++;
	return calloc( 1, bytes > 0 ? bytes : 1 );
}

static void t_Free( void *buf ) {
	if ( buf ) {
		test_malloc_live[rec_side & 1]--;
	}
	free( buf );
}

/* cvars: one table per side, with the engine's Cvar_Get and Cvar_Set
   semantics for what the renderer does with them */
static cvar_t *cvars[2];

static cvar_t *cvar_find( int s, const char *name ) {
	cvar_t *v;
	for ( v = cvars[s]; v; v = v->next ) {
		if ( !Q_stricmp( v->name, name ) ) {
			return v;
		}
	}
	return NULL;
}

static char *copy( const char *s ) {
	char *p = malloc( strlen( s ) + 1 );
	strcpy( p, s );
	return p;
}

static cvar_t *cvar_new( int s, const char *name, const char *value, int flags ) {
	cvar_t *v = calloc( 1, sizeof( *v ) );
	v->name = copy( name );
	v->string = copy( value );
	v->resetString = copy( value );
	v->flags = flags;
	v->modified = qtrue;
	v->modificationCount = 1;
	v->value = atof( value );
	v->integer = atoi( value );
	v->next = cvars[s];
	cvars[s] = v;
	return v;
}

static void cvar_set( cvar_t *v, const char *value ) {
	if ( !strcmp( v->string, value ) ) {
		return;
	}
	free( v->string );
	v->string = copy( value );
	v->value = atof( value );
	v->integer = atoi( value );
	v->modified = qtrue;
	v->modificationCount++;
}

static cvar_t *t_Cvar_Get( const char *name, const char *value, int flags ) {
	int s = rec_side & 1;
	cvar_t *v = cvar_find( s, name );

	L( "Cvar_Get %s \"%s\" %x", name, value, flags );
	if ( v ) {
		v->flags |= flags;
		return v;
	}
	return cvar_new( s, name, value, flags );
}

static void t_Cvar_Set( const char *name, const char *value ) {
	int s = rec_side & 1;
	cvar_t *v = cvar_find( s, name );

	L( "Cvar_Set %s \"%s\"", name, value );
	if ( !v ) {
		cvar_new( s, name, value, 0 );
		return;
	}
	cvar_set( v, value );
}

/* sets a cvar on both sides (created as the user would if missing) */
void test_cvar_set( const char *name, const char *value ) {
	int s;
	for ( s = 0; s < 2; s++ ) {
		cvar_t *v = cvar_find( s, name );
		if ( v ) {
			cvar_set( v, value );
		} else {
			cvar_new( s, name, value, 0 );
		}
	}
}

/* the side's cvar (NULL if none) */
cvar_t *test_cvar( int side, const char *name ) {
	return cvar_find( side & 1, name );
}

/* commands */
#define MAX_CMDS 64
typedef struct {
	char name[64];
	void ( *fn )( void );
} cmd_t;
static cmd_t cmds[2][MAX_CMDS];

static void t_Cmd_AddCommand( const char *name, void ( *cmd )( void ) ) {
	int i, s = rec_side & 1;
	L( "Cmd_AddCommand %s", name );
	for ( i = 0; i < MAX_CMDS; i++ ) {
		if ( cmds[s][i].fn && !Q_stricmp( cmds[s][i].name, name ) ) {
			L( "Cmd_AddCommand: %s already defined", name );
			return;
		}
	}
	for ( i = 0; i < MAX_CMDS; i++ ) {
		if ( !cmds[s][i].fn ) {
			Q_strncpyz( cmds[s][i].name, name, sizeof( cmds[s][i].name ) );
			cmds[s][i].fn = cmd;
			return;
		}
	}
	fprintf( stderr, "support.c: too many commands\n" );
	abort();
}

static void t_Cmd_RemoveCommand( const char *name ) {
	int i, s = rec_side & 1;
	L( "Cmd_RemoveCommand %s", name );
	for ( i = 0; i < MAX_CMDS; i++ ) {
		if ( cmds[s][i].fn && !Q_stricmp( cmds[s][i].name, name ) ) {
			cmds[s][i].fn = NULL;
		}
	}
}

#define MAX_ARGS 16
static int cmdArgc;
static char cmdArgv[MAX_ARGS][256];

static int t_Cmd_Argc( void ) { return cmdArgc; }
static char *t_Cmd_Argv( int i ) {
	static char empty[1];
	if ( i < 0 || i >= cmdArgc ) {
		return empty;
	}
	return cmdArgv[i];
}

/* sets argv from a line (split at spaces) */
void test_cmd_args( const char *line ) {
	cmdArgc = 0;
	while ( *line && cmdArgc < MAX_ARGS ) {
		int n = 0;
		while ( *line == ' ' ) {
			line++;
		}
		if ( !*line ) {
			break;
		}
		while ( *line && *line != ' ' ) {
			if ( n < 255 ) {
				cmdArgv[cmdArgc][n++] = *line;
			}
			line++;
		}
		cmdArgv[cmdArgc][n] = 0;
		cmdArgc++;
	}
}

/* the current side's command for argv[0] of line, or NULL */
void *test_cmd_find( const char *line ) {
	int i, s = rec_side & 1;
	test_cmd_args( line );
	if ( !cmdArgc ) {
		return NULL;
	}
	for ( i = 0; i < MAX_CMDS; i++ ) {
		if ( cmds[s][i].fn && !Q_stricmp( cmds[s][i].name, cmdArgv[0] ) ) {
			return (void *)cmds[s][i].fn;
		}
	}
	return NULL;
}

static void run_cmd( void *fn ) {
	( (void ( * )( void ))fn )();
}

/* runs a registered command (argv from line) on the current side inside
   test_guard: -1 if no such command, 1 if it ended in an error, else 0 */
int test_cmd( const char *line ) {
	void *fn = test_cmd_find( line );
	if ( !fn ) {
		L( "no command: %s", line );
		return -1;
	}
	return test_guard( run_cmd, fn );
}

static void t_Cmd_ExecuteText( int when, const char *text ) { L( "Cmd_ExecuteText %d %s", when, text ); }

static void t_CM_DrawDebugSurface( void ( *drawPoly )( int color, int numPoints, float *points ) ) {
	/* two polygons for the renderer's R_DebugPolygon (r_debugSurface) */
	static float tri[3][3] = { { 0, 0, 0 }, { 64, 0, 0 }, { 0, 64, 32 } };
	static float quad[4][3] = { { -32, -32, 8 }, { 32, -32, 8 }, { 32, 32, 8 }, { -32, 32, 8 } };
	L( "CM_DrawDebugSurface" );
	if ( drawPoly ) {
		drawPoly( 1, 3, tri[0] );
		drawPoly( 6, 4, quad[0] );
	}
}

/* the file system, served by the test (the pak files) */
typedef int ( *test_fs_read_t )( const char *name, void **data );
typedef char *( *test_fs_list_t )( const char *dir, const char *ext, int *count );
static test_fs_read_t fs_read;
static test_fs_list_t fs_list;

/* read(name, &data): the length or -1; with data non-NULL, *data is a
   malloc'd copy with a 0 after it. list(dir, ext, &count): malloc'd
   NUL-separated names (count of them), or NULL. */
void test_set_fs( test_fs_read_t read, test_fs_list_t list ) {
	fs_read = read;
	fs_list = list;
}

static int t_FS_FileIsInPAK( const char *name, int *pCheckSum ) {
	int len = fs_read ? fs_read( name, NULL ) : -1;
	L( "FS_FileIsInPAK %s %d", name, len >= 0 );
	if ( pCheckSum ) {
		*pCheckSum = 0;
	}
	return len >= 0 ? 1 : -1;
}

static int t_FS_ReadFile( const char *name, void **buf ) {
	void *data = NULL;
	int len = fs_read ? fs_read( name, buf ? &data : NULL ) : -1;

	L( "FS_ReadFile %s %d", name, len );
	if ( buf ) {
		*buf = len >= 0 ? data : NULL;
		if ( len >= 0 ) {
			test_files_live[rec_side & 1]++;
		}
	}
	return len;
}

static void t_FS_FreeFile( void *buf ) {
	if ( !buf ) {
		t_Error( ERR_FATAL, "FS_FreeFile( NULL )" );
	}
	test_files_live[rec_side & 1]--;
	free( buf );
}

static char **t_FS_ListFiles( const char *name, const char *extension, int *numfilesfound ) {
	int i, count = 0;
	char *names = fs_list ? fs_list( name, extension, &count ) : NULL;
	char **list, *p;

	L( "FS_ListFiles %s %s %d", name, extension, count );
	*numfilesfound = count;
	if ( !names || !count ) {
		free( names );
		return NULL;
	}
	list = calloc( count + 1, sizeof( *list ) );
	for ( i = 0, p = names; i < count; i++ ) {
		list[i] = copy( p );
		p += strlen( p ) + 1;
	}
	free( names );
	return list;
}

static void t_FS_FreeFileList( char **list ) {
	int i;
	if ( !list ) {
		return;
	}
	for ( i = 0; list[i]; i++ ) {
		free( list[i] );
	}
	free( list );
}

static void t_FS_WriteFile( const char *qpath, const void *buffer, int size ) {
	L( "FS_WriteFile %s %d %016llx", qpath, size, (unsigned long long)test_hash( buffer, size > 0 ? size : 0 ) );
}

/* test_file_exists: whether every file exists (for the screenshot names) */
int test_file_exists;
static qboolean t_FS_FileExists( const char *file ) {
	L( "FS_FileExists %s", file );
	return test_file_exists ? qtrue : qfalse;
}

static int cinNext[2];
static void t_CIN_UploadCinematic( int handle ) { L( "CIN_UploadCinematic %d", handle ); }
static int t_CIN_PlayCinematic( const char *arg0, int xpos, int ypos, int width, int height, int bits ) {
	int h = cinNext[rec_side & 1]++;
	L( "CIN_PlayCinematic %s %d %d %d %d %d = %d", arg0, xpos, ypos, width, height, bits, h );
	return h;
}
static e_status t_CIN_RunCinematic( int handle ) {
	L( "CIN_RunCinematic %d", handle );
	return FMV_PLAY;
}

refimport_t test_import;
refimport_t jpeg_test_ri;	/* the JPEG library's ri */

static void import_init( void ) {
	refimport_t *r = &test_import;
	memset( r, 0, sizeof( *r ) );
	r->Printf = t_Printf;
	r->Error = t_Error;
	r->Milliseconds = t_Milliseconds;
	r->Hunk_Alloc = t_Hunk_Alloc;
	r->Hunk_AllocateTempMemory = t_Hunk_AllocateTempMemory;
	r->Hunk_FreeTempMemory = t_Hunk_FreeTempMemory;
	r->Malloc = t_Malloc;
	r->Free = t_Free;
	r->Cvar_Get = t_Cvar_Get;
	r->Cvar_Set = t_Cvar_Set;
	r->Cmd_AddCommand = t_Cmd_AddCommand;
	r->Cmd_RemoveCommand = t_Cmd_RemoveCommand;
	r->Cmd_Argc = t_Cmd_Argc;
	r->Cmd_Argv = t_Cmd_Argv;
	r->Cmd_ExecuteText = t_Cmd_ExecuteText;
	r->CM_DrawDebugSurface = t_CM_DrawDebugSurface;
	r->FS_FileIsInPAK = t_FS_FileIsInPAK;
	r->FS_ReadFile = t_FS_ReadFile;
	r->FS_FreeFile = t_FS_FreeFile;
	r->FS_ListFiles = t_FS_ListFiles;
	r->FS_FreeFileList = t_FS_FreeFileList;
	r->FS_WriteFile = t_FS_WriteFile;
	r->FS_FileExists = t_FS_FileExists;
	r->CIN_UploadCinematic = t_CIN_UploadCinematic;
	r->CIN_PlayCinematic = t_CIN_PlayCinematic;
	r->CIN_RunCinematic = t_CIN_RunCinematic;
	jpeg_test_ri = *r;
}

/* ------------------------------------------------------------------ */
/* the engine functions the renderers call directly (and q3shared) */

void QDECL Com_Printf( const char *fmt, ... ) {
	char buf[32768];
	va_list ap;

	va_start( ap, fmt );
	vsnprintf( buf, sizeof( buf ), fmt, ap );
	va_end( ap );
	L( "C %s", buf );
}

void QDECL Com_Error( int level, const char *fmt, ... ) {
	va_list ap;
	va_start( ap, fmt );
	error_v( level, fmt, ap );
	va_end( ap );
}

void Com_Memset( void *dest, const int val, const size_t count ) {
	memset( dest, val, count );
}

void Com_Memcpy( void *dest, const void *src, const size_t count ) {
	memcpy( dest, src, count );
}

/* a fixed pattern per cluster, so R_inPVS has something to answer */
byte *CM_ClusterPVS( int cluster ) {
	static byte pvs[8192];
	int i;
	for ( i = 0; i < (int)sizeof( pvs ); i++ ) {
		pvs[i] = (byte)( ( cluster * 2654435761u + i * 40503u ) >> 13 );
	}
	return pvs;
}

qboolean Sys_LowPhysicalMemory( void ) {
	return qfalse;
}

/* ------------------------------------------------------------------ */

/* everything per side back to the start: log, hunk, cvars, commands, GL
   client state, counters (the files and the GL configuration stay) */
void test_side_reset( int side ) {
	int s = side & 1;
	cvar_t *v, *next;

	test_log_clear( s );
	hunkUsed[s] = 0;
	for ( v = cvars[s]; v; v = next ) {
		next = v->next;
		free( v->name );
		free( v->string );
		free( v->resetString );
		free( v );
	}
	cvars[s] = NULL;
	memset( cmds[s], 0, sizeof( cmds[s] ) );
	memset( &gls[s], 0, sizeof( gls[s] ) );
	ms[s] = 0;
	cinNext[s] = 0;
	test_temp_live[s] = test_malloc_live[s] = test_files_live[s] = 0;
}

/* call once: the import table and the default GL configuration */
void test_init( void ) {
	static int done;
	if ( done ) {
		return;
	}
	done = 1;
	import_init();
	test_gl_default();
	test_side_reset( 0 );
	test_side_reset( 1 );
}
