/*
 * tgacmp: compare two directories of Quake III screenshots (shotNNNN.tga)
 * frame by frame.
 *
 * Copyright (C) 2026 the Quake III Arena port contributors.
 * Licensed under the GNU General Public License, version 2 or later.
 *
 * Neither NVIDIA FLIP nor ImageMagick is installed on the build host, so this
 * computes the same PSNR as ImageMagick's "compare -metric PSNR": the mean
 * squared error over all R, G and B samples, each normalised to [0,1], and
 * PSNR = 10 * log10(1 / MSE). Identical frames give "inf".
 *
 * usage: tgacmp [-t threshold_db] [-v] refdir testdir
 *   Prints one line per frame that is below the threshold (every frame with
 *   -v), then a summary. Exit status 0 if every reference frame exists in
 *   testdir with the same size and PSNR >= threshold, 1 otherwise.
 */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
	int w, h;
	unsigned char *rgb; /* w*h*3, top-down, RGB */
} image_t;

static int load_tga(const char *path, image_t *img) {
	unsigned char hdr[18];
	FILE *f = fopen(path, "rb");
	int bpp, x, y;
	unsigned char *row;
	if (!f)
		return 0;
	if (fread(hdr, 1, 18, f) != 18) {
		fclose(f);
		return 0;
	}
	if (hdr[2] != 2 || (hdr[16] != 24 && hdr[16] != 32)) {
		fprintf(stderr, "%s: only uncompressed 24/32-bit TGA supported\n", path);
		fclose(f);
		return 0;
	}
	fseek(f, hdr[0], SEEK_CUR); /* image ID */
	img->w = hdr[12] | hdr[13] << 8;
	img->h = hdr[14] | hdr[15] << 8;
	bpp = hdr[16] / 8;
	img->rgb = malloc((size_t)img->w * img->h * 3);
	row = malloc((size_t)img->w * bpp);
	for (y = 0; y < img->h; y++) {
		/* bit 5 of the descriptor set means top-down; Q3 writes bottom-up */
		int dy = (hdr[17] & 0x20) ? y : img->h - 1 - y;
		unsigned char *d = img->rgb + (size_t)dy * img->w * 3;
		if (fread(row, bpp, img->w, f) != (size_t)img->w) {
			fprintf(stderr, "%s: truncated\n", path);
			free(row);
			fclose(f);
			return 0;
		}
		for (x = 0; x < img->w; x++) {
			d[x * 3 + 0] = row[x * bpp + 2];
			d[x * 3 + 1] = row[x * bpp + 1];
			d[x * 3 + 2] = row[x * bpp + 0];
		}
	}
	free(row);
	fclose(f);
	return 1;
}

int main(int argc, char **argv) {
	double thresh = 0, minpsnr = INFINITY, sumpsnr = 0;
	int verbose = 0, i, n = 0, nfail = 0, nident = 0, nmissing = 0, worst = -1;
	int finite = 0;
	const char *refdir, *testdir;

	while (argc > 1 && argv[1][0] == '-') {
		if (!strcmp(argv[1], "-t") && argc > 2) {
			thresh = atof(argv[2]);
			argv += 2;
			argc -= 2;
		} else if (!strcmp(argv[1], "-v")) {
			verbose = 1;
			argv++;
			argc--;
		} else {
			break;
		}
	}
	if (argc != 3) {
		fprintf(stderr, "usage: tgacmp [-t threshold_db] [-v] refdir testdir\n");
		return 2;
	}
	refdir = argv[1];
	testdir = argv[2];

	for (i = 0; i <= 9999; i++) {
		char rp[4096], tp[4096];
		image_t a, b;
		double sse = 0, mse, psnr;
		long ndiff = 0;
		int maxd = 0;
		size_t k, np;

		snprintf(rp, sizeof rp, "%s/shot%04d.tga", refdir, i);
		snprintf(tp, sizeof tp, "%s/shot%04d.tga", testdir, i);
		if (!load_tga(rp, &a))
			break;
		n++;
		if (!load_tga(tp, &b)) {
			printf("frame %04d MISSING\n", i);
			nmissing++;
			nfail++;
			free(a.rgb);
			continue;
		}
		if (a.w != b.w || a.h != b.h) {
			printf("frame %04d SIZE %dx%d vs %dx%d\n", i, a.w, a.h, b.w, b.h);
			nfail++;
			free(a.rgb);
			free(b.rgb);
			continue;
		}
		np = (size_t)a.w * a.h;
		for (k = 0; k < np; k++) {
			int px = 0, c;
			for (c = 0; c < 3; c++) {
				int d = abs(a.rgb[k * 3 + c] - b.rgb[k * 3 + c]);
				sse += (double)d * d;
				if (d > maxd)
					maxd = d;
				px |= d;
			}
			if (px)
				ndiff++;
		}
		mse = sse / (np * 3.0 * 255.0 * 255.0);
		psnr = mse == 0 ? INFINITY : 10.0 * log10(1.0 / mse);
		if (psnr == INFINITY)
			nident++;
		else {
			sumpsnr += psnr;
			finite++;
		}
		if (worst < 0 || psnr < minpsnr) {
			minpsnr = psnr;
			worst = i;
		}
		if (psnr < thresh)
			nfail++;
		if (verbose || psnr < thresh)
			printf("frame %04d psnr %8.3f maxdiff %3d diffpx %7ld%s\n", i, psnr, maxd,
			       ndiff, psnr < thresh ? " FAIL" : "");
		free(a.rgb);
		free(b.rgb);
	}
	if (n == 0) {
		printf("no reference frames in %s\n", refdir);
		return 2;
	}
	/* frames the test produced beyond the reference count are also a failure */
	{
		char tp[4096];
		FILE *f;
		snprintf(tp, sizeof tp, "%s/shot%04d.tga", testdir, n);
		if ((f = fopen(tp, "rb"))) {
			fclose(f);
			printf("test has more frames than the reference (%d)\n", n);
			nfail++;
		}
	}
	printf("summary: frames %d identical %d missing %d below %.2f dB: %d; "
	       "min psnr %.3f (frame %04d); mean finite psnr %.3f\n",
	       n, nident, nmissing, thresh, nfail - nmissing, minpsnr, worst,
	       finite ? sumpsnr / finite : INFINITY);
	printf("result: %s\n", nfail ? "FAIL" : "PASS");
	return nfail ? 1 : 0;
}
