package identity

import (
	"crypto/sha256"
	"strconv"
	"strings"
	"sync"
	"time"
)

// The sign-in throttle's limits: five tries in a minute that begins with the
// first.
const (
	MaxSignIns     = 5
	ThrottleWindow = time.Minute
	// maxThrottleKeys bounds what the throttle holds: a flood of emails makes
	// new pairs wait for a minute, never the process grow.
	maxThrottleKeys = 100_000
)

// Throttle counts sign-in tries by email and address, in this process. A second
// process counts apart; the upgrade is to keep the counts in the database.
type Throttle struct {
	mu      sync.Mutex
	windows map[[sha256.Size]byte]window
}

type window struct {
	opened time.Time
	tries  int
}

func NewThrottle() *Throttle {
	return &Throttle{windows: map[[sha256.Size]byte]window{}}
}

// ThrottleKey names who is throttled: the email as the account has it, whatever
// letter case and spaces it was typed with, and the client's address.
func ThrottleKey(email, address string) string {
	return strings.ToLower(strings.TrimSpace(email)) + "|" + address
}

// AccountThrottleKey names who is throttled on the account page: the account,
// by its id so that no spelling of its email splits the count, and the client's
// address. It holds no email, so it is never a sign-in's key.
func AccountThrottleKey(accountID int64, address string) string {
	return "account:" + strconv.FormatInt(accountID, 10) + "|" + address
}

// Take counts a try, and says false, counting nothing, once the key has had its
// five. It is counted before the password is looked at, so tries made at the
// same time cannot all be looked at; a success clears the count.
func (t *Throttle) Take(now time.Time, key string) bool {
	hashed := sha256.Sum256([]byte(key))

	t.mu.Lock()
	defer t.mu.Unlock()

	current, held := t.windows[hashed]
	if held && now.Sub(current.opened) >= ThrottleWindow {
		current, held = window{}, false
	}
	switch {
	case !held:
		if len(t.windows) >= maxThrottleKeys && !t.sweep(now) {
			return false
		}
		current = window{opened: now}
	case current.tries >= MaxSignIns:
		return false
	}
	current.tries++
	t.windows[hashed] = current

	return true
}

// Clear forgets the key's count: its sign-in succeeded.
func (t *Throttle) Clear(key string) {
	hashed := sha256.Sum256([]byte(key))

	t.mu.Lock()
	defer t.mu.Unlock()
	delete(t.windows, hashed)
}

// sweep drops the windows that are over, and says whether that made room.
func (t *Throttle) sweep(now time.Time) bool {
	for key, held := range t.windows {
		if now.Sub(held.opened) >= ThrottleWindow {
			delete(t.windows, key)
		}
	}

	return len(t.windows) < maxThrottleKeys
}
