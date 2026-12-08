/* What the test drivers (driver.c, built once against the oracle and once
   against the port) and the test support (support.c) share with the Rust
   tests (src/lib.rs mirrors these structs).

   Part of the GPL Quake III Arena source port, GPLv2 or later. */
#ifndef JT_H
#define JT_H

#include <setjmp.h>

/* Decompression: what LoadJPG does, plus the options it leaves at their
   defaults. A negative value (or 0 for the scale) leaves the default. */
typedef struct {
	int out_color_space;
	int dct_method;
	int do_fancy_upsampling;
	int scale_num, scale_denom;
	int quantize_colors;
	int buffered_image;
	int raw_data_out;		/* read with jpeg_read_raw_data */
	int lines_per_call;		/* rows per jpeg_read_scanlines call (LoadJPG: 1) */
	int trace_level;
	int require_image;		/* jpeg_read_header's argument (LoadJPG: TRUE) */
	int src_len;			/* >= 0: the port's bounded source over src_len bytes */
	int load_jpg;			/* 1: exactly LoadJPG (alpha set to 255 when 4 components) */
} jt_dparams;

#define JT_STATE 4096

typedef struct {
	unsigned char *pic;		/* ri.Malloc'd output, as LoadJPG's */
	int pic_size;
	int width, height, components;
	int header_ret;
	int stage;			/* 1 header read, 2 started, 3 all lines read, 4 finished, 5 destroyed */
	int error;			/* ri.Error was called */
	int lines;			/* rows read */
	int num_warnings, msg_code, msg_parm[8];
	int nstate;
	int state[JT_STATE];		/* cinfo's fields at each stage, see dump_d */
} jt_dresult;

/* Compression: what SaveJPG does, plus options. */
typedef struct {
	int width, height, input_components, in_color_space;
	int quality, force_baseline;	/* quality < 0: no jpeg_set_quality */
	int linear_scale;		/* >= 0: jpeg_set_linear_quality(linear_scale) */
	int jpeg_color_space;		/* >= 0: jpeg_set_colorspace */
	int optimize_coding, smoothing_factor, restart_interval, restart_in_rows;
	int progressive;		/* jpeg_simple_progression */
	int dct_method;
	int h_samp[4], v_samp[4];	/* 0: default */
	int write_JFIF_header, write_Adobe_marker, density_unit, X_density, Y_density;
	int CCIR601_sampling;
	int lines_per_call;		/* SaveJPG: 1 */
	int bottom_up;			/* SaveJPG's row order */
	const unsigned char *comment;	/* jpeg_write_marker(JPEG_COM) after start */
	int comment_len;
	int tables_only;		/* jpeg_write_tables instead of an image */
	int suppress_tables;		/* jpeg_start_compress's write_all_tables = !this */
	int stdio_dest;			/* jpeg_stdio_dest on an open_memstream */
	int out_size;			/* the destination buffer size */
	int trace_level;
} jt_cparams;

typedef struct {
	unsigned char *out;		/* malloc'd destination (not ri.Malloc) */
	int out_len;			/* hackSize, or the memstream's length */
	int error;
	int stage;
	int lines;
	int num_warnings, msg_code, msg_parm[8];
	int nstate;
	int state[JT_STATE];
} jt_cresult;

/* support.c */
extern __thread jmp_buf *jt_jmp;
void jt_log( const char *fmt, ... );

#endif
