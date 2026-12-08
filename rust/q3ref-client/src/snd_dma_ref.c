/* snd_dma.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include "snd_dma.c"

int *ref_snd_started( void ) {
	return &s_soundStarted;
}
qboolean *ref_snd_muted( void ) {
	return &s_soundMuted;
}
int *ref_snd_listener_number( void ) {
	return &listener_number;
}
float *ref_snd_listener_origin( void ) {
	return listener_origin;
}
float *ref_snd_listener_axis( void ) {
	return listener_axis[0];
}
loopSound_t *ref_snd_loopSounds( void ) {
	return loopSounds;
}
channel_t **ref_snd_channel_freelist( void ) {
	return &freelist;
}
sfx_t **ref_snd_sfxHash( void ) {
	return sfxHash;
}
fileHandle_t *ref_snd_backgroundFile( void ) {
	return &s_backgroundFile;
}
wavinfo_t *ref_snd_backgroundInfo( void ) {
	return &s_backgroundInfo;
}
int *ref_snd_backgroundSamples( void ) {
	return &s_backgroundSamples;
}
char *ref_snd_backgroundLoop( void ) {
	return s_backgroundLoop;
}
int ref_snd_HashSFXName( const char *name ) {
	return S_HashSFXName( name );
}
sfx_t *ref_snd_FindName( const char *name ) {
	return S_FindName( name );
}
