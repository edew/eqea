/* sdl_snd.c, with its static functions and variables reachable from the
   tests */
#include "sdl/sdl_snd.c"

void ref_SNDDMA_Callback( void *userdata, SDL_AudioStream *s, int additional, int total ) {
	SNDDMA_Callback( userdata, s, additional, total );
}
int *ref_p_dmapos( void ) { return &dmapos; }
int *ref_p_dmasize( void ) { return &dmasize; }
SDL_AudioStream **ref_p_stream( void ) { return &stream; }
