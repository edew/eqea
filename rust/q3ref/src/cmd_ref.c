/* cmd.c, with ways for tests to start again and to set argv. */
#include "../../code/qcommon/cmd.c"

void ref_cmd_reset( void ) {
	cmd_functions = NULL;
	cmd_argc = 0;
	cmd_wait = 0;
	Cbuf_Init();
}

/* argc strings packed one after another, as the tokenizer leaves them */
void ref_cmd_set_args( const char *packed, int len, int count ) {
	int i;
	char *p = cmd_tokenized;
	memcpy( cmd_tokenized, packed, len );
	cmd_tokenized[len] = 0;
	for ( i = 0; i < count; i++ ) {
		cmd_argv[i] = p;
		p += strlen( p ) + 1;
	}
	cmd_argc = count;
}
