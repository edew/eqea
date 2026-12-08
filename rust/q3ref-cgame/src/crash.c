// For the lockstep test (tests/lockstep.rs): a crash (SIGSEGV, SIGBUS,
// SIGFPE, SIGILL) inside a module call becomes an abandoned call, as a
// G_ERROR is, instead of the end of the test process. The callback gets the
// signal and the faulting pc and says whether to abandon the innermost
// q3rc_call (it is not in one: the default action, the process dies).
#define _GNU_SOURCE
#include <signal.h>
#include <stdint.h>
#include <string.h>
#include <ucontext.h>

extern void q3rc_abort(void);

typedef int (*q3rc_crash_t)(int sig, uintptr_t pc);
static q3rc_crash_t crash_cb;

static void on_crash(int sig, siginfo_t *info, void *uc) {
	uintptr_t pc = 0;
	(void)info;
#if defined(__x86_64__)
	pc = (uintptr_t)((ucontext_t *)uc)->uc_mcontext.gregs[REG_RIP];
#endif
	if (crash_cb && crash_cb(sig, pc)) {
		// SA_NODEFER: the signal is not left blocked after the longjmp
		q3rc_abort();
	}
	signal(sig, SIG_DFL);
}

void q3rc_catch_crashes(q3rc_crash_t cb) {
	static const int sigs[] = { SIGSEGV, SIGBUS, SIGFPE, SIGILL };
	struct sigaction sa;
	unsigned i;

	crash_cb = cb;
	memset(&sa, 0, sizeof(sa));
	sa.sa_sigaction = on_crash;
	sa.sa_flags = SA_SIGINFO | SA_NODEFER;
	sigemptyset(&sa.sa_mask);
	for (i = 0; i < sizeof(sigs) / sizeof(sigs[0]); i++) {
		sigaction(sigs[i], &sa, 0);
	}
}
