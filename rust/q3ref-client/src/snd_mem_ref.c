/* snd_mem.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include "snd_mem.c"

sndBuffer **ref_snd_mem_buffer( void ) {
	return &buffer;
}
sndBuffer **ref_snd_mem_freelist( void ) {
	return &freelist;
}
int *ref_snd_mem_inUse( void ) {
	return &inUse;
}
int *ref_snd_mem_totalInUse( void ) {
	return &totalInUse;
}
wavinfo_t ref_snd_GetWavinfo( char *name, byte *wav, int wavlength ) {
	return GetWavinfo( name, wav, wavlength );
}
void ref_snd_ResampleSfx( sfx_t *sfx, int inrate, int inwidth, byte *data, qboolean compressed ) {
	ResampleSfx( sfx, inrate, inwidth, data, compressed );
}
int ref_snd_ResampleSfxRaw( short *sfx, int inrate, int inwidth, int samples, byte *data ) {
	return ResampleSfxRaw( sfx, inrate, inwidth, samples, data );
}
