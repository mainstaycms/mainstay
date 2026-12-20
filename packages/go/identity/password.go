// Package identity is the pure half of who signs in to the admin: how a
// password is kept and checked, the sign-in throttle, and the words of the mail
// an account is sent. It reads no database and no request.
package identity

import (
	"context"
	"crypto/rand"
	"crypto/subtle"
	"encoding/base64"
	"fmt"
	"strconv"
	"strings"

	"golang.org/x/crypto/argon2"
)

// The parameters every new hash is made with, which contract/identity.md
// ("Passwords") fixes for every app.
const (
	memoryKiB = 47104
	passes    = 1
	lanes     = 1
	saltBytes = 16
	tagBytes  = 32
)

// A stored hash names its own parameters, and is checked by them. These bound
// what a stored string may ask of a check, so a row that someone wrote cannot
// make a sign-in allocate without limit.
const (
	maxMemoryKiB = 128 * 1024
	maxPasses    = 8
	maxLanes     = 16
	minSaltBytes = 8
	maxSaltBytes = 64
	minTagBytes  = 16
	maxTagBytes  = 64
)

// MaxConcurrentHashes is how many hashes run at once: each takes 46 MiB, and
// sign-ins are open to anyone.
const MaxConcurrentHashes = 4

// IsBlank says a password is nothing but what PHP's trim() takes off, which
// Laravel's `required` rule reads as no password at all, so every app refuses
// one alike, on signing in and on choosing it.
func IsBlank(password string) bool {
	return strings.Trim(password, " \t\n\r\v\x00") == ""
}

var phcEncoding = base64.RawStdEncoding.Strict()

// Hasher makes and checks Argon2id hashes, at most MaxConcurrentHashes at a time.
type Hasher struct {
	slots chan struct{}
}

func NewHasher() *Hasher {
	return &Hasher{slots: make(chan struct{}, MaxConcurrentHashes)}
}

// Make is the PHC string of a password, with a salt of its own.
func (h *Hasher) Make(ctx context.Context, password string) (string, error) {
	salt := make([]byte, saltBytes)
	if _, err := rand.Read(salt); err != nil {
		return "", fmt.Errorf("making a salt: %w", err)
	}
	if err := h.acquire(ctx); err != nil {
		return "", err
	}
	defer h.release()

	return encode(contractParameters, salt, derive(password, salt, contractParameters)), nil
}

// Check says whether the password is the stored hash's, and whether that hash
// already has the contract's parameters, so a sign-in may rewrite it if not. A
// stored value that is no Argon2id string of version 19 is no password.
func (h *Hasher) Check(ctx context.Context, password, stored string) (matches, current bool, err error) {
	parameters, salt, tag, ok := decode(stored)
	if !ok {
		return false, false, h.Spend(ctx, password)
	}
	if err := h.acquire(ctx); err != nil {
		return false, false, err
	}
	defer h.release()

	derived := argon2.IDKey([]byte(password), salt, parameters.passes, parameters.memoryKiB, parameters.lanes, uint32(len(tag)))

	return subtle.ConstantTimeCompare(derived, tag) == 1, parameters == contractParameters && len(tag) == tagBytes, nil
}

// Spend does the work of a check for an email no account has, so a sign-in
// does not tell whether it does.
func (h *Hasher) Spend(ctx context.Context, password string) error {
	if err := h.acquire(ctx); err != nil {
		return err
	}
	defer h.release()
	derive(password, make([]byte, saltBytes), contractParameters)

	return nil
}

func (h *Hasher) acquire(ctx context.Context) error {
	select {
	case h.slots <- struct{}{}:
		return nil
	case <-ctx.Done():
		return ctx.Err()
	}
}

func (h *Hasher) release() { <-h.slots }

type parameters struct {
	memoryKiB uint32
	passes    uint32
	lanes     uint8
}

var contractParameters = parameters{memoryKiB: memoryKiB, passes: passes, lanes: lanes}

func derive(password string, salt []byte, p parameters) []byte {
	return argon2.IDKey([]byte(password), salt, p.passes, p.memoryKiB, p.lanes, tagBytes)
}

func encode(p parameters, salt, tag []byte) string {
	return fmt.Sprintf("$argon2id$v=%d$m=%d,t=%d,p=%d$%s$%s", argon2.Version, p.memoryKiB, p.passes, p.lanes,
		phcEncoding.EncodeToString(salt), phcEncoding.EncodeToString(tag))
}

// decode reads a PHC string of Argon2id version 19, and says false for any
// other and for one outside the bounds.
func decode(stored string) (p parameters, salt, tag []byte, ok bool) {
	fields := strings.Split(stored, "$")
	if len(fields) != 6 || fields[0] != "" || fields[1] != "argon2id" || fields[2] != "v="+strconv.Itoa(argon2.Version) {
		return parameters{}, nil, nil, false
	}

	var memory, passCount, laneCount uint64
	costs := strings.Split(fields[3], ",")
	if len(costs) != 3 || !readCost(costs[0], "m=", &memory) || !readCost(costs[1], "t=", &passCount) || !readCost(costs[2], "p=", &laneCount) {
		return parameters{}, nil, nil, false
	}
	salt, saltErr := phcEncoding.DecodeString(fields[4])
	tag, tagErr := phcEncoding.DecodeString(fields[5])
	withinBounds := memory >= 8*laneCount && memory <= maxMemoryKiB &&
		passCount >= 1 && passCount <= maxPasses &&
		laneCount >= 1 && laneCount <= maxLanes &&
		saltErr == nil && len(salt) >= minSaltBytes && len(salt) <= maxSaltBytes &&
		tagErr == nil && len(tag) >= minTagBytes && len(tag) <= maxTagBytes
	if !withinBounds {
		return parameters{}, nil, nil, false
	}

	return parameters{memoryKiB: uint32(memory), passes: uint32(passCount), lanes: uint8(laneCount)}, salt, tag, true
}

func readCost(field, prefix string, into *uint64) bool {
	digits, found := strings.CutPrefix(field, prefix)
	if !found || digits == "" || len(digits) > 10 {
		return false
	}
	value, err := strconv.ParseUint(digits, 10, 64)
	*into = value

	return err == nil && strconv.FormatUint(value, 10) == digits
}
