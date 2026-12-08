/* cl_cin.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include <stddef.h>

#include "cl_cin.c"

/* ---- the static state ---- */
cinematics_t *ref_cin_state( void ) { return &cin; }
cin_cache *ref_cin_table( void ) { return cinTable; }
int *ref_cin_currentHandle( void ) { return &currentHandle; }
int *ref_cin_CL_handle( void ) { return &CL_handle; }

/* 0 YY, 1 UB, 2 UG, 3 VG, 4 VR */
long *ref_cin_yuv_tab( int which ) {
	switch ( which ) {
	case 0: return ROQ_YY_tab;
	case 1: return ROQ_UB_tab;
	case 2: return ROQ_UG_tab;
	case 3: return ROQ_VG_tab;
	default: return ROQ_VR_tab;
	}
}

/* 2, 4 or 8 */
unsigned short *ref_cin_vq( int which ) {
	return which == 2 ? vq2 : which == 4 ? vq4 : vq8;
}

/* the layout of the two structs the C defines in cl_cin.c, for the
   tests to check types.rs against */
void ref_cin_sizes( long *out ) {
	out[0] = sizeof( cinematics_t );
	out[1] = offsetof( cinematics_t, qStatus );
	out[2] = offsetof( cinematics_t, currentHandle );
	out[3] = sizeof( cin_cache );
	out[4] = offsetof( cin_cache, iFile );
	out[5] = offsetof( cin_cache, VQ0 );
	out[6] = offsetof( cin_cache, gray );
	out[7] = offsetof( cin_cache, t );
	out[8] = offsetof( cin_cache, buf );
	out[9] = offsetof( cin_cache, drawY );
}

/* ---- the static functions ---- */
int ref_cin_HandleForVideo( void ) { return CIN_HandleForVideo(); }
void ref_cin_RllSetupTable( void ) { RllSetupTable(); }
void ref_cin_move8_32( byte *src, byte *dst, int spl ) { move8_32( src, dst, spl ); }
void ref_cin_move4_32( byte *src, byte *dst, int spl ) { move4_32( src, dst, spl ); }
void ref_cin_blit8_32( byte *src, byte *dst, int spl ) { blit8_32( src, dst, spl ); }
void ref_cin_blit4_32( byte *src, byte *dst, int spl ) { blit4_32( src, dst, spl ); }
void ref_cin_blit2_32( byte *src, byte *dst, int spl ) { blit2_32( src, dst, spl ); }
void ref_cin_blitVQQuad32fs( byte **status, unsigned char *data ) { blitVQQuad32fs( status, data ); }
void ref_cin_ROQ_GenYUVTables( void ) { ROQ_GenYUVTables(); }
unsigned short ref_cin_yuv_to_rgb( long y, long u, long v ) { return yuv_to_rgb( y, u, v ); }
unsigned int ref_cin_yuv_to_rgb24( long y, long u, long v ) { return yuv_to_rgb24( y, u, v ); }
void ref_cin_decodeCodeBook( byte *input, unsigned short roq_flags ) { decodeCodeBook( input, roq_flags ); }
void ref_cin_recurseQuad( long startX, long startY, long quadSize, long xOff, long yOff ) {
	recurseQuad( startX, startY, quadSize, xOff, yOff );
}
void ref_cin_setupQuad( long xOff, long yOff ) { setupQuad( xOff, yOff ); }
void ref_cin_readQuadInfo( byte *qData ) { readQuadInfo( qData ); }
void ref_cin_RoQPrepMcomp( long xoff, long yoff ) { RoQPrepMcomp( xoff, yoff ); }
void ref_cin_initRoQ( void ) { initRoQ(); }
void ref_cin_RoQReset( void ) { RoQReset(); }
void ref_cin_RoQInterrupt( void ) { RoQInterrupt(); }
void ref_cin_RoQ_init( void ) { RoQ_init(); }
void ref_cin_RoQShutdown( void ) { RoQShutdown(); }
