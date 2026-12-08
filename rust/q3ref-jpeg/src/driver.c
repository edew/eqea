/* The uses of the jpeg library the tests drive: tr_image.c's LoadJPG and
   SaveJPG (with the jpeg_start_compress, jpeg_write_scanlines and
   destination manager tr_image.c defines itself), plus the options and
   entry points they leave alone, so that every compiled module runs.

   Built twice (driver_ref.c, driver_port.c): against the oracle, where
   rename.h turns every library name into ref_*, and against the port,
   where every library call goes through jt_port, a table of function
   pointers the Rust tests fill from q3jpeg. Errors: ri.Error (support.c)
   longjmps back here.

   Part of the GPL Quake III Arena source port, GPLv2 or later. The LoadJPG
   and SaveJPG code is from code/renderer/tr_image.c, Copyright (C) 1999-2005
   Id Software, Inc., which itself follows the IJG's example.c. */
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define JPEG_INTERNALS
#include "jpeglib.h"
#include "jerror.h"
#include "jt.h"

typedef unsigned char byte;

#ifdef JT_PORT
void jpeg_q3_mem_src( j_decompress_ptr cinfo, const unsigned char *infile, size_t len );

#define JT_API(X) \
	X(jpeg_std_error) X(jpeg_create_decompress) X(jpeg_stdio_src) X(jpeg_read_header) \
	X(jpeg_start_decompress) X(jpeg_read_scanlines) X(jpeg_read_raw_data) \
	X(jpeg_finish_decompress) X(jpeg_destroy_decompress) X(jpeg_create_compress) \
	X(jpeg_set_defaults) X(jpeg_set_quality) X(jpeg_set_linear_quality) X(jpeg_set_colorspace) \
	X(jpeg_simple_progression) X(jpeg_suppress_tables) X(jinit_compress_master) \
	X(jpeg_finish_compress) X(jpeg_destroy_compress) X(jpeg_write_marker) X(jpeg_write_tables) \
	X(jpeg_read_coefficients) X(jpeg_copy_critical_parameters) X(jpeg_write_coefficients) \
	X(jpeg_stdio_dest) X(jpeg_q3_mem_src) X(jpeg_has_multiple_scans) X(jpeg_abort_decompress)

#define JT_MEMBER(f) __typeof__(&f) f;
struct jt_api { JT_API(JT_MEMBER) };
struct jt_api jt_port;
#define JT_COUNT(f) + 1
const int jt_port_count = 0 JT_API(JT_COUNT);

#define jpeg_std_error (*jt_port.jpeg_std_error)
#define jpeg_create_decompress (*jt_port.jpeg_create_decompress)
#define jpeg_stdio_src (*jt_port.jpeg_stdio_src)
#define jpeg_read_header (*jt_port.jpeg_read_header)
#define jpeg_start_decompress (*jt_port.jpeg_start_decompress)
#define jpeg_read_scanlines (*jt_port.jpeg_read_scanlines)
#define jpeg_read_raw_data (*jt_port.jpeg_read_raw_data)
#define jpeg_finish_decompress (*jt_port.jpeg_finish_decompress)
#define jpeg_destroy_decompress (*jt_port.jpeg_destroy_decompress)
#define jpeg_create_compress (*jt_port.jpeg_create_compress)
#define jpeg_set_defaults (*jt_port.jpeg_set_defaults)
#define jpeg_set_quality (*jt_port.jpeg_set_quality)
#define jpeg_set_linear_quality (*jt_port.jpeg_set_linear_quality)
#define jpeg_set_colorspace (*jt_port.jpeg_set_colorspace)
#define jpeg_simple_progression (*jt_port.jpeg_simple_progression)
#define jpeg_suppress_tables (*jt_port.jpeg_suppress_tables)
#define jinit_compress_master (*jt_port.jinit_compress_master)
#define jpeg_finish_compress (*jt_port.jpeg_finish_compress)
#define jpeg_destroy_compress (*jt_port.jpeg_destroy_compress)
#define jpeg_write_marker (*jt_port.jpeg_write_marker)
#define jpeg_write_tables (*jt_port.jpeg_write_tables)
#define jpeg_read_coefficients (*jt_port.jpeg_read_coefficients)
#define jpeg_copy_critical_parameters (*jt_port.jpeg_copy_critical_parameters)
#define jpeg_write_coefficients (*jt_port.jpeg_write_coefficients)
#define jpeg_stdio_dest (*jt_port.jpeg_stdio_dest)
#define jpeg_q3_mem_src (*jt_port.jpeg_q3_mem_src)
#define jpeg_has_multiple_scans (*jt_port.jpeg_has_multiple_scans)
#define jpeg_abort_decompress (*jt_port.jpeg_abort_decompress)

#define JT(name) port_##name
#else
#define JT(name) ref_##name
#endif

/* ---------------------------------------------------------------------- */
/* cinfo's fields, as ints, for the tests to compare */

typedef struct { int *s; int n; } dump_t;

static void put( dump_t *d, int v ) {
	if ( d->n < JT_STATE ) {
		d->s[d->n] = v;
	}
	d->n++;
}

static void dump_tables( dump_t *d, JQUANT_TBL **q, JHUFF_TBL **dc, JHUFF_TBL **ac ) {
	int i, j;

	for ( i = 0; i < NUM_QUANT_TBLS; i++ ) {
		put( d, q[i] != NULL );
		if ( q[i] ) {
			for ( j = 0; j < DCTSIZE2; j++ ) put( d, q[i]->quantval[j] );
			put( d, q[i]->sent_table );
		}
	}
	for ( i = 0; i < NUM_HUFF_TBLS * 2; i++ ) {
		JHUFF_TBL *h = i < NUM_HUFF_TBLS ? dc[i] : ac[i - NUM_HUFF_TBLS];
		put( d, h != NULL );
		if ( h ) {
			/* only the values bits[] counts: jcparam.c's add_huff_table
			   copies 256 bytes from tables that are shorter, so the rest
			   is whatever the compiler put after them */
			int count = 0;
			for ( j = 0; j < 17; j++ ) put( d, h->bits[j] );
			for ( j = 1; j <= 16; j++ ) count += h->bits[j];
			for ( j = 0; j < count && j < 256; j++ ) put( d, h->huffval[j] );
			put( d, h->sent_table );
		}
	}
}

static void dump_comp( dump_t *d, jpeg_component_info *c ) {
	put( d, c->component_id );
	put( d, c->component_index );
	put( d, c->h_samp_factor );
	put( d, c->v_samp_factor );
	put( d, c->quant_tbl_no );
	put( d, c->dc_tbl_no );
	put( d, c->ac_tbl_no );
	put( d, c->width_in_blocks );
	put( d, c->height_in_blocks );
	put( d, c->DCT_scaled_size );
	put( d, c->downsampled_width );
	put( d, c->downsampled_height );
	put( d, c->component_needed );
	put( d, c->MCU_width );
	put( d, c->MCU_height );
	put( d, c->MCU_blocks );
	put( d, c->MCU_sample_width );
	put( d, c->last_col_width );
	put( d, c->last_row_height );
}

/* deep: also the components and tables (not after an error: error_exit has
   freed them) */
static void dump_d( dump_t *d, j_decompress_ptr c, int deep ) {
	int i;

	put( d, -1000 - c->global_state );
	put( d, c->image_width );
	put( d, c->image_height );
	put( d, c->num_components );
	put( d, c->jpeg_color_space );
	put( d, c->out_color_space );
	put( d, c->scale_num );
	put( d, c->scale_denom );
	put( d, (int)( c->output_gamma * 1000 ) );
	put( d, c->buffered_image );
	put( d, c->raw_data_out );
	put( d, c->dct_method );
	put( d, c->do_fancy_upsampling );
	put( d, c->do_block_smoothing );
	put( d, c->quantize_colors );
	put( d, c->dither_mode );
	put( d, c->two_pass_quantize );
	put( d, c->desired_number_of_colors );
	put( d, c->enable_1pass_quant );
	put( d, c->enable_external_quant );
	put( d, c->enable_2pass_quant );
	put( d, c->output_width );
	put( d, c->output_height );
	put( d, c->out_color_components );
	put( d, c->output_components );
	put( d, c->rec_outbuf_height );
	put( d, c->actual_number_of_colors );
	put( d, c->output_scanline );
	put( d, c->input_scan_number );
	put( d, c->input_iMCU_row );
	put( d, c->output_scan_number );
	put( d, c->output_iMCU_row );
	put( d, c->data_precision );
	put( d, c->progressive_mode );
	put( d, c->arith_code );
	put( d, c->restart_interval );
	put( d, c->saw_JFIF_marker );
	put( d, c->density_unit );
	put( d, c->X_density );
	put( d, c->Y_density );
	put( d, c->saw_Adobe_marker );
	put( d, c->Adobe_transform );
	put( d, c->CCIR601_sampling );
	put( d, c->max_h_samp_factor );
	put( d, c->max_v_samp_factor );
	put( d, c->min_DCT_scaled_size );
	put( d, c->total_iMCU_rows );
	put( d, c->comps_in_scan );
	put( d, c->MCUs_per_row );
	put( d, c->MCU_rows_in_scan );
	put( d, c->blocks_in_MCU );
	put( d, c->Ss );
	put( d, c->Se );
	put( d, c->Ah );
	put( d, c->Al );
	put( d, c->unread_marker );
	put( d, c->err->num_warnings );
	put( d, c->err->msg_code );
	if ( !deep ) {
		return;
	}
	if ( c->comp_info ) {
		for ( i = 0; i < c->num_components; i++ ) {
			dump_comp( d, &c->comp_info[i] );
		}
	}
	for ( i = 0; i < c->comps_in_scan; i++ ) {
		put( d, c->cur_comp_info[i] ? (int)( c->cur_comp_info[i] - c->comp_info ) : -1 );
	}
	for ( i = 0; i < c->blocks_in_MCU; i++ ) {
		put( d, c->MCU_membership[i] );
	}
	dump_tables( d, c->quant_tbl_ptrs, c->dc_huff_tbl_ptrs, c->ac_huff_tbl_ptrs );
	if ( c->src ) {
		put( d, (int)c->src->bytes_in_buffer );
	}
}

static void dump_c( dump_t *d, j_compress_ptr c, int deep ) {
	int i, j;

	put( d, -2000 - c->global_state );
	put( d, c->image_width );
	put( d, c->image_height );
	put( d, c->input_components );
	put( d, c->in_color_space );
	put( d, (int)( c->input_gamma * 1000 ) );
	put( d, c->data_precision );
	put( d, c->num_components );
	put( d, c->jpeg_color_space );
	put( d, c->num_scans );
	put( d, c->raw_data_in );
	put( d, c->arith_code );
	put( d, c->optimize_coding );
	put( d, c->CCIR601_sampling );
	put( d, c->smoothing_factor );
	put( d, c->dct_method );
	put( d, c->restart_interval );
	put( d, c->restart_in_rows );
	put( d, c->write_JFIF_header );
	put( d, c->density_unit );
	put( d, c->X_density );
	put( d, c->Y_density );
	put( d, c->write_Adobe_marker );
	put( d, c->next_scanline );
	put( d, c->progressive_mode );
	put( d, c->max_h_samp_factor );
	put( d, c->max_v_samp_factor );
	put( d, c->total_iMCU_rows );
	put( d, c->comps_in_scan );
	put( d, c->MCUs_per_row );
	put( d, c->MCU_rows_in_scan );
	put( d, c->blocks_in_MCU );
	put( d, c->Ss );
	put( d, c->Se );
	put( d, c->Ah );
	put( d, c->Al );
	put( d, c->err->num_warnings );
	put( d, c->err->msg_code );
	if ( !deep ) {
		return;
	}
	if ( c->comp_info ) {
		for ( i = 0; i < c->num_components; i++ ) {
			dump_comp( d, &c->comp_info[i] );
		}
	}
	if ( c->scan_info ) {
		for ( i = 0; i < c->num_scans; i++ ) {
			const jpeg_scan_info *s = &c->scan_info[i];
			put( d, s->comps_in_scan );
			for ( j = 0; j < s->comps_in_scan && j < MAX_COMPS_IN_SCAN; j++ ) put( d, s->component_index[j] );
			put( d, s->Ss );
			put( d, s->Se );
			put( d, s->Ah );
			put( d, s->Al );
		}
	}
	dump_tables( d, c->quant_tbl_ptrs, c->dc_huff_tbl_ptrs, c->ac_huff_tbl_ptrs );
}

static void err_out( struct jpeg_error_mgr *e, int *num_warnings, int *msg_code, int *parm ) {
	int i;

	*num_warnings = e->num_warnings;
	*msg_code = e->msg_code;
	for ( i = 0; i < 8; i++ ) {
		parm[i] = e->msg_parm.i[i];
	}
}

/* ---------------------------------------------------------------------- */
/* LoadJPG (tr_image.c), with the options */

void *jt_ri_malloc( int bytes );

int JT(jt_load)( unsigned char *fbuffer, const jt_dparams *p, jt_dresult *r ) {
	struct jpeg_decompress_struct cinfo;
	struct jpeg_error_mgr jerr;
	JSAMPARRAY buffer;
	int row_stride;
	unsigned char *out;
	byte *bbuf;
	jmp_buf jb;
	dump_t d;
	unsigned char *rows[64];
	int n, i;

	memset( r, 0, sizeof( *r ) );
	memset( &cinfo, 0, sizeof( cinfo ) );
	/* msg_parm is only partly set by each message: no stack garbage */
	memset( &jerr, 0, sizeof( jerr ) );
	d.s = r->state;
	d.n = 0;
	jt_jmp = &jb;
	if ( setjmp( jb ) ) {
		jt_jmp = NULL;
		r->error = 1;
		dump_d( &d, &cinfo, 0 );
		err_out( &jerr, &r->num_warnings, &r->msg_code, r->msg_parm );
		r->nstate = d.n;
		return 0;
	}

	cinfo.err = jpeg_std_error( &jerr );
	if ( p->trace_level >= 0 ) {
		jerr.trace_level = p->trace_level;
	}
	jpeg_create_decompress( &cinfo );
#ifdef JT_PORT
	if ( p->src_len >= 0 ) {
		jpeg_q3_mem_src( &cinfo, fbuffer, p->src_len );
	} else
#endif
	jpeg_stdio_src( &cinfo, fbuffer );

	r->header_ret = jpeg_read_header( &cinfo, p->require_image );
	r->stage = 1;
	dump_d( &d, &cinfo, 1 );
	if ( r->header_ret != JPEG_HEADER_OK ) {
		jpeg_destroy_decompress( &cinfo );
		r->stage = 5;
		jt_jmp = NULL;
		err_out( &jerr, &r->num_warnings, &r->msg_code, r->msg_parm );
		r->nstate = d.n;
		return 1;
	}
	put( &d, jpeg_has_multiple_scans( &cinfo ) );

	if ( p->out_color_space >= 0 ) cinfo.out_color_space = p->out_color_space;
	if ( p->dct_method >= 0 ) cinfo.dct_method = p->dct_method;
	if ( p->do_fancy_upsampling >= 0 ) cinfo.do_fancy_upsampling = p->do_fancy_upsampling;
	if ( p->scale_num > 0 ) cinfo.scale_num = p->scale_num;
	if ( p->scale_denom > 0 ) cinfo.scale_denom = p->scale_denom;
	if ( p->quantize_colors >= 0 ) cinfo.quantize_colors = p->quantize_colors;
	if ( p->buffered_image >= 0 ) cinfo.buffered_image = p->buffered_image;
	if ( p->raw_data_out > 0 ) cinfo.raw_data_out = TRUE;

	(void) jpeg_start_decompress( &cinfo );
	r->stage = 2;
	dump_d( &d, &cinfo, 1 );

	row_stride = cinfo.output_width * cinfo.output_components;
	r->pic_size = cinfo.output_width * cinfo.output_height * cinfo.output_components;
	out = jt_ri_malloc( r->pic_size );
	r->pic = out;
	r->width = cinfo.output_width;
	r->height = cinfo.output_height;
	r->components = cinfo.output_components;

	if ( p->raw_data_out > 0 ) {
		/* the components' rows, one iMCU row at a time, each component's
		   samples after the last's */
		JSAMPROW crows[MAX_COMPONENTS][DCTSIZE * 4];
		JSAMPARRAY planes[MAX_COMPONENTS];
		int c, lines = cinfo.max_v_samp_factor * DCTSIZE, at = 0;
		static __thread unsigned char sink[8192];

		for ( c = 0; c < cinfo.num_components; c++ ) {
			jpeg_component_info *ci = &cinfo.comp_info[c];
			planes[c] = crows[c];
			for ( i = 0; i < ci->v_samp_factor * DCTSIZE; i++ ) {
				crows[c][i] = sink;
			}
		}
		while ( cinfo.output_scanline < cinfo.output_height ) {
			for ( c = 0; c < cinfo.num_components; c++ ) {
				jpeg_component_info *ci = &cinfo.comp_info[c];
				int w = ci->width_in_blocks * DCTSIZE;
				for ( i = 0; i < ci->v_samp_factor * DCTSIZE; i++ ) {
					if ( at + w <= r->pic_size ) {
						crows[c][i] = out + at;
						at += w;
					} else {
						crows[c][i] = sink;
					}
				}
			}
			n = jpeg_read_raw_data( &cinfo, planes, lines );
			r->lines += n;
			if ( n == 0 ) {
				break;
			}
		}
	} else {
		while ( cinfo.output_scanline < cinfo.output_height ) {
			if ( p->lines_per_call <= 1 ) {
				bbuf = ( ( out + ( row_stride * cinfo.output_scanline ) ) );
				buffer = &bbuf;
				n = jpeg_read_scanlines( &cinfo, buffer, 1 );
			} else {
				int want = p->lines_per_call > 64 ? 64 : p->lines_per_call;
				for ( i = 0; i < want; i++ ) {
					unsigned line = cinfo.output_scanline + i;
					rows[i] = out + row_stride * ( line < cinfo.output_height ? line : cinfo.output_height - 1 );
				}
				n = jpeg_read_scanlines( &cinfo, rows, want );
			}
			r->lines += n;
			if ( n == 0 ) {
				break;
			}
		}
	}
	r->stage = 3;

	if ( p->load_jpg && cinfo.output_components == 4 ) {
		/* clear all the alphas to 255 (LoadJPG does it whatever
		   output_components is: past the buffer for grayscale) */
		int j;
		byte *buf = out;

		j = cinfo.output_width * cinfo.output_height * 4;
		for ( i = 3; i < j; i += 4 ) {
			buf[i] = 255;
		}
	}

	(void) jpeg_finish_decompress( &cinfo );
	r->stage = 4;
	dump_d( &d, &cinfo, 0 );
	err_out( &jerr, &r->num_warnings, &r->msg_code, r->msg_parm );
	jpeg_destroy_decompress( &cinfo );
	r->stage = 5;
	jt_jmp = NULL;
	r->nstate = d.n;
	return 1;
}

/* ---------------------------------------------------------------------- */
/* SaveJPG (tr_image.c), with the options */

typedef struct {
	struct jpeg_destination_mgr pub;

	byte *outfile;
	int size;
} my_destination_mgr;

typedef my_destination_mgr *my_dest_ptr;

static __thread int hackSize;

static void init_destination( j_compress_ptr cinfo ) {
	my_dest_ptr dest = (my_dest_ptr)cinfo->dest;

	dest->pub.next_output_byte = dest->outfile;
	dest->pub.free_in_buffer = dest->size;
}

static boolean empty_output_buffer( j_compress_ptr cinfo ) {
	return TRUE;
}

static void term_destination( j_compress_ptr cinfo ) {
	my_dest_ptr dest = (my_dest_ptr)cinfo->dest;
	size_t datacount = dest->size - dest->pub.free_in_buffer;
	hackSize = datacount;
}

static void jpegDest( j_compress_ptr cinfo, byte *outfile, int size ) {
	my_dest_ptr dest;

	if ( cinfo->dest == NULL ) {
		cinfo->dest = (struct jpeg_destination_mgr *)( *cinfo->mem->alloc_small )(
			(j_common_ptr)cinfo, JPOOL_PERMANENT, sizeof( my_destination_mgr ) );
	}

	dest = (my_dest_ptr)cinfo->dest;
	dest->pub.init_destination = init_destination;
	dest->pub.empty_output_buffer = empty_output_buffer;
	dest->pub.term_destination = term_destination;
	dest->outfile = outfile;
	dest->size = size;
}

/* tr_image.c's (jcapistd.c is not built) */
static void jt_start_compress( j_compress_ptr cinfo, boolean write_all_tables ) {
	if ( cinfo->global_state != CSTATE_START )
		ERREXIT1( cinfo, JERR_BAD_STATE, cinfo->global_state );

	if ( write_all_tables )
		jpeg_suppress_tables( cinfo, FALSE );

	( *cinfo->err->reset_error_mgr )( (j_common_ptr)cinfo );
	( *cinfo->dest->init_destination )( cinfo );
	jinit_compress_master( cinfo );
	( *cinfo->master->prepare_for_pass )( cinfo );
	cinfo->next_scanline = 0;
	cinfo->global_state = ( cinfo->raw_data_in ? CSTATE_RAW_OK : CSTATE_SCANNING );
}

static JDIMENSION jt_write_scanlines( j_compress_ptr cinfo, JSAMPARRAY scanlines, JDIMENSION num_lines ) {
	JDIMENSION row_ctr, rows_left;

	if ( cinfo->global_state != CSTATE_SCANNING )
		ERREXIT1( cinfo, JERR_BAD_STATE, cinfo->global_state );
	if ( cinfo->next_scanline >= cinfo->image_height )
		WARNMS( cinfo, JWRN_TOO_MUCH_DATA );

	if ( cinfo->progress != NULL ) {
		cinfo->progress->pass_counter = (long)cinfo->next_scanline;
		cinfo->progress->pass_limit = (long)cinfo->image_height;
		( *cinfo->progress->progress_monitor )( (j_common_ptr)cinfo );
	}

	if ( cinfo->master->call_pass_startup )
		( *cinfo->master->pass_startup )( cinfo );

	rows_left = cinfo->image_height - cinfo->next_scanline;
	if ( num_lines > rows_left )
		num_lines = rows_left;

	row_ctr = 0;
	( *cinfo->main->process_data )( cinfo, scanlines, &row_ctr, num_lines );
	cinfo->next_scanline += row_ctr;
	return row_ctr;
}

int JT(jt_save)( const jt_cparams *p, const unsigned char *image, jt_cresult *r ) {
	struct jpeg_compress_struct cinfo;
	struct jpeg_error_mgr jerr;
	JSAMPROW rows[64];
	int row_stride, i;
	unsigned char *out = NULL;
	FILE *f = NULL;
	char *mem = NULL;
	size_t memlen = 0;
	jmp_buf jb;
	dump_t d;

	memset( r, 0, sizeof( *r ) );
	memset( &cinfo, 0, sizeof( cinfo ) );
	/* msg_parm is only partly set by each message: no stack garbage */
	memset( &jerr, 0, sizeof( jerr ) );
	d.s = r->state;
	d.n = 0;
	hackSize = 0;
	jt_jmp = &jb;
	if ( setjmp( jb ) ) {
		jt_jmp = NULL;
		r->error = 1;
		dump_c( &d, &cinfo, 0 );
		err_out( &jerr, &r->num_warnings, &r->msg_code, r->msg_parm );
		r->nstate = d.n;
		if ( f ) {
			fclose( f );
			r->out = (unsigned char *)mem;
			r->out_len = memlen;
		}
		return 0;
	}

	cinfo.err = jpeg_std_error( &jerr );
	if ( p->trace_level >= 0 ) {
		jerr.trace_level = p->trace_level;
	}
	jpeg_create_compress( &cinfo );

	if ( p->stdio_dest ) {
		f = open_memstream( &mem, &memlen );
		jpeg_stdio_dest( &cinfo, f );
	} else {
		out = malloc( p->out_size > 0 ? p->out_size : 1 );
		memset( out, 0xcc, p->out_size > 0 ? p->out_size : 1 );
		r->out = out;
		jpegDest( &cinfo, out, p->out_size );
	}

	cinfo.image_width = p->width;
	cinfo.image_height = p->height;
	cinfo.input_components = p->input_components;
	cinfo.in_color_space = p->in_color_space;
	jpeg_set_defaults( &cinfo );
	if ( p->jpeg_color_space >= 0 ) jpeg_set_colorspace( &cinfo, p->jpeg_color_space );
	if ( p->quality >= 0 ) jpeg_set_quality( &cinfo, p->quality, p->force_baseline );
	if ( p->linear_scale >= 0 ) jpeg_set_linear_quality( &cinfo, p->linear_scale, p->force_baseline );
	if ( p->optimize_coding >= 0 ) cinfo.optimize_coding = p->optimize_coding;
	if ( p->smoothing_factor >= 0 ) cinfo.smoothing_factor = p->smoothing_factor;
	if ( p->restart_interval >= 0 ) cinfo.restart_interval = p->restart_interval;
	if ( p->restart_in_rows >= 0 ) cinfo.restart_in_rows = p->restart_in_rows;
	if ( p->dct_method >= 0 ) cinfo.dct_method = p->dct_method;
	if ( p->write_JFIF_header >= 0 ) cinfo.write_JFIF_header = p->write_JFIF_header;
	if ( p->write_Adobe_marker >= 0 ) cinfo.write_Adobe_marker = p->write_Adobe_marker;
	if ( p->density_unit >= 0 ) cinfo.density_unit = p->density_unit;
	if ( p->X_density >= 0 ) cinfo.X_density = p->X_density;
	if ( p->Y_density >= 0 ) cinfo.Y_density = p->Y_density;
	if ( p->CCIR601_sampling >= 0 ) cinfo.CCIR601_sampling = p->CCIR601_sampling;
	for ( i = 0; i < cinfo.num_components && i < 4; i++ ) {
		if ( p->h_samp[i] > 0 ) cinfo.comp_info[i].h_samp_factor = p->h_samp[i];
		if ( p->v_samp[i] > 0 ) cinfo.comp_info[i].v_samp_factor = p->v_samp[i];
	}
	if ( p->progressive ) jpeg_simple_progression( &cinfo );
	r->stage = 1;
	dump_c( &d, &cinfo, 1 );

	if ( p->tables_only ) {
		jpeg_write_tables( &cinfo );
		r->stage = 4;
	} else {
		jt_start_compress( &cinfo, !p->suppress_tables );
		r->stage = 2;
		if ( p->comment ) {
			jpeg_write_marker( &cinfo, JPEG_COM, p->comment, p->comment_len );
		}

		row_stride = p->width * p->input_components;
		while ( cinfo.next_scanline < cinfo.image_height ) {
			int want = p->lines_per_call <= 1 ? 1 : p->lines_per_call > 64 ? 64 : p->lines_per_call;
			int n;
			for ( i = 0; i < want; i++ ) {
				unsigned line = cinfo.next_scanline + i;
				if ( line >= cinfo.image_height ) line = cinfo.image_height - 1;
				if ( p->bottom_up ) {
					rows[i] = (JSAMPROW)&image[( ( cinfo.image_height - 1 ) * row_stride ) - line * row_stride];
				} else {
					rows[i] = (JSAMPROW)&image[line * row_stride];
				}
			}
			n = jt_write_scanlines( &cinfo, rows, want );
			r->lines += n;
			if ( n == 0 ) {
				break;
			}
		}
		r->stage = 3;
		jpeg_finish_compress( &cinfo );
		r->stage = 4;
	}
	dump_c( &d, &cinfo, 1 );
	err_out( &jerr, &r->num_warnings, &r->msg_code, r->msg_parm );
	jpeg_destroy_compress( &cinfo );
	r->stage = 5;
	jt_jmp = NULL;
	r->nstate = d.n;
	if ( f ) {
		fclose( f );
		r->out = (unsigned char *)mem;
		r->out_len = memlen;
	} else {
		r->out_len = hackSize;
	}
	return 1;
}

/* ---------------------------------------------------------------------- */
/* Transcoding, as jpegtran does (jdtrans.c, jctrans.c). This build cannot
   read a file's coefficients (jpeg_read_coefficients needs multi-scan
   support, which jmorecfg.h leaves out: mode 1 shows the error), so mode 0
   writes coefficients made up from seed with the parameters of the file's
   header (jpeg_copy_critical_parameters). */

static unsigned next_rand( unsigned *s ) {
	*s = *s * 1103515245u + 12345u;
	return ( *s >> 8 ) & 0xffff;
}

int JT(jt_transcode)( unsigned char *fbuffer, int mode, int optimize, int progressive, unsigned seed,
		int out_size, jt_cresult *r ) {
	struct jpeg_decompress_struct src;
	struct jpeg_compress_struct dst;
	struct jpeg_error_mgr jsrc, jdst;
	jvirt_barray_ptr coefs[MAX_COMPONENTS];
	unsigned char *out;
	jmp_buf jb;
	dump_t d;
	int ci, maxh, maxv;

	memset( r, 0, sizeof( *r ) );
	memset( &src, 0, sizeof( src ) );
	memset( &dst, 0, sizeof( dst ) );
	memset( &jsrc, 0, sizeof( jsrc ) );
	memset( &jdst, 0, sizeof( jdst ) );
	d.s = r->state;
	d.n = 0;
	hackSize = 0;
	out = malloc( out_size > 0 ? out_size : 1 );
	memset( out, 0xcc, out_size > 0 ? out_size : 1 );
	r->out = out;
	jt_jmp = &jb;
	if ( setjmp( jb ) ) {
		jt_jmp = NULL;
		r->error = 1;
		if ( r->stage >= 2 ) {
			err_out( &jdst, &r->num_warnings, &r->msg_code, r->msg_parm );
		} else {
			err_out( &jsrc, &r->num_warnings, &r->msg_code, r->msg_parm );
		}
		r->nstate = d.n;
		return 0;
	}

	src.err = jpeg_std_error( &jsrc );
	jpeg_create_decompress( &src );
	dst.err = jpeg_std_error( &jdst );
	jpeg_create_compress( &dst );
	jpeg_stdio_src( &src, fbuffer );
	(void) jpeg_read_header( &src, TRUE );
	if ( mode == 1 ) {
		(void) jpeg_read_coefficients( &src );
	}
	r->stage = 1;
	dump_d( &d, &src, 1 );
	r->stage = 2;
	jpeg_copy_critical_parameters( &src, &dst );
	if ( optimize ) dst.optimize_coding = TRUE;
	if ( progressive ) jpeg_simple_progression( &dst );
	jpegDest( &dst, out, out_size );
	dump_c( &d, &dst, 1 );

	/* the coefficient arrays, sized as jcmaster.c's initial_setup sizes
	   the components, padded to whole MCUs */
	maxh = maxv = 1;
	for ( ci = 0; ci < dst.num_components; ci++ ) {
		if ( dst.comp_info[ci].h_samp_factor > maxh ) maxh = dst.comp_info[ci].h_samp_factor;
		if ( dst.comp_info[ci].v_samp_factor > maxv ) maxv = dst.comp_info[ci].v_samp_factor;
	}
	for ( ci = 0; ci < dst.num_components; ci++ ) {
		jpeg_component_info *c = &dst.comp_info[ci];
		JDIMENSION w = ( dst.image_width * c->h_samp_factor + maxh * DCTSIZE - 1 ) / ( maxh * DCTSIZE );
		JDIMENSION h = ( dst.image_height * c->v_samp_factor + maxv * DCTSIZE - 1 ) / ( maxv * DCTSIZE );
		w = ( w + c->h_samp_factor - 1 ) / c->h_samp_factor * c->h_samp_factor;
		h = ( h + c->v_samp_factor - 1 ) / c->v_samp_factor * c->v_samp_factor;
		coefs[ci] = ( *dst.mem->request_virt_barray )( (j_common_ptr)&dst, JPOOL_IMAGE, TRUE, w, h,
			(JDIMENSION)c->v_samp_factor );
	}
	jpeg_write_coefficients( &dst, coefs );
	r->stage = 3;
	for ( ci = 0; ci < dst.num_components; ci++ ) {
		jpeg_component_info *c = &dst.comp_info[ci];
		JDIMENSION row, rows = ( c->height_in_blocks + c->v_samp_factor - 1 ) / c->v_samp_factor * c->v_samp_factor;
		for ( row = 0; row < rows; row += c->v_samp_factor ) {
			JBLOCKARRAY b = ( *dst.mem->access_virt_barray )( (j_common_ptr)&dst, coefs[ci], row,
				(JDIMENSION)c->v_samp_factor, TRUE );
			int y, k;
			JDIMENSION x;
			for ( y = 0; y < c->v_samp_factor; y++ ) {
				for ( x = 0; x < c->width_in_blocks; x++ ) {
					for ( k = 0; k < DCTSIZE2; k++ ) {
						unsigned v = next_rand( &seed );
						/* mostly zeros, the DC larger, the rest small */
						b[y][x][k] = k == 0 ? (JCOEF)( (int)( v % 2001 ) - 1000 )
							: ( v & 7 ) == 0 ? (JCOEF)( (int)( ( v >> 3 ) % 129 ) - 64 ) : 0;
					}
				}
			}
		}
	}
	jpeg_finish_compress( &dst );
	r->stage = 4;
	dump_c( &d, &dst, 1 );
	jpeg_abort_decompress( &src );
	err_out( &jdst, &r->num_warnings, &r->msg_code, r->msg_parm );
	jpeg_destroy_compress( &dst );
	jpeg_destroy_decompress( &src );
	r->stage = 5;
	jt_jmp = NULL;
	r->out_len = hackSize;
	r->nstate = d.n;
	return 1;
}
