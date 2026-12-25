// Parity helper for Fase 4: builds/decodes wakapi_auth cookies exactly like
// the Go implementation (HKDF key derivation + gorilla/securecookie with the
// JSON serializer), so the parity harness can prove cross-implementation
// cookie acceptance in both directions.
//
// Modes:
//   cookiegen-go hash <password>
//   cookiegen-go cookie --key <b64> --username <id> (--hash <stored> | --binding <hex>) [--ttl N] [--now-offset N]
//   cookiegen-go decode --key <b64> --value <cookie>
package main

import (
	"crypto/hkdf"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"runtime"
	"strings"
	"time"

	"github.com/alexedwards/argon2id"
	"github.com/gorilla/securecookie"
)

const authKeyDeriveInfo = "AUTH-KEY;SIGNED:HMAC-SHA256;ENCRYPTED:AES-256-CTR"

// mirrors routes/utils.CookieKeyData
type cookieKeyData struct {
	Username string `json:"username,omitempty"`
	Password string `json:"password,omitempty"` // sha256 hex binding
	Expiry   int64  `json:"expiry,omitempty"`
}

func deriveAuthKeys(keyB64 string) (hashKey, blockKey []byte, err error) {
	raw, err := base64.StdEncoding.DecodeString(strings.TrimSpace(keyB64))
	if err != nil {
		return nil, nil, fmt.Errorf("decode key: %w", err)
	}
	// mirrors config/cookie.go deriveKey: hkdf.Key(sha256.New, bytes, nil, info, 64+32)
	okm, err := hkdf.Key(sha256.New, raw, nil, authKeyDeriveInfo, 64+32)
	if err != nil {
		return nil, nil, err
	}
	return okm[:64], okm[64:], nil
}

func binding(passwordHash string) string {
	sum := sha256.Sum256([]byte(passwordHash))
	return fmt.Sprintf("%x", sum)
}

func main() {
	if len(os.Args) < 2 {
		usage()
	}
	switch os.Args[1] {
	case "hash":
		if len(os.Args) != 3 {
			usage()
		}
		// mirrors utils.HashArgon2Id (pepper empty in parity)
		params := *argon2id.DefaultParams
		if params.Parallelism == 0 {
			params.Parallelism = uint8(min(runtime.NumCPU(), 255))
		}
		h, err := argon2id.CreateHash(os.Args[2], &params)
		if err != nil {
			fatal(err)
		}
		fmt.Println(h)
	case "cookie":
		fs := flag.NewFlagSet("cookie", flag.ExitOnError)
		key := fs.String("key", "", "base64 cookie key")
		username := fs.String("username", "", "username")
		hash := fs.String("hash", "", "stored password hash")
		bindingHex := fs.String("binding", "", "explicit (possibly wrong) binding hex")
		ttl := fs.Int64("ttl", 172800, "cookie ttl seconds")
		nowOffset := fs.Int64("now-offset", 0, "offset added to now for expiry")
		fs.Parse(os.Args[2:])
		if *key == "" || *username == "" || (*hash == "" && *bindingHex == "") {
			usage()
		}
		hashKey, blockKey, err := deriveAuthKeys(*key)
		if err != nil {
			fatal(err)
		}
		sc := securecookie.New(hashKey, blockKey)
		sc.SetSerializer(securecookie.JSONEncoder{})
		pwBinding := *bindingHex
		if pwBinding == "" {
			pwBinding = binding(*hash)
		}
		data := cookieKeyData{
			Username: *username,
			Password: pwBinding,
			Expiry:   time.Now().Unix() + *nowOffset + *ttl,
		}
		encoded, err := sc.Encode("wakapi_auth", data)
		if err != nil {
			fatal(err)
		}
		fmt.Println(encoded)
	case "decode":
		fs := flag.NewFlagSet("decode", flag.ExitOnError)
		key := fs.String("key", "", "base64 cookie key")
		value := fs.String("value", "", "cookie value")
		fs.Parse(os.Args[2:])
		hashKey, blockKey, err := deriveAuthKeys(*key)
		if err != nil {
			fatal(err)
		}
		sc := securecookie.New(hashKey, blockKey)
		sc.SetSerializer(securecookie.JSONEncoder{})
		var data cookieKeyData
		if err := sc.Decode("wakapi_auth", *value, &data); err != nil {
			fmt.Fprintf(os.Stderr, "decode failed: %v\n", err)
			os.Exit(1)
		}
		out, _ := json.Marshal(data)
		fmt.Println(string(out))
	default:
		usage()
	}
}

func usage() {
	fmt.Fprintln(os.Stderr, "usage: cookiegen-go hash <password> | cookiegen-go cookie --key <b64> --username <id> (--hash <stored> | --binding <hex>) [--ttl N] [--now-offset N] | cookiegen-go decode --key <b64> --value <cookie>")
	os.Exit(2)
}

func fatal(err error) {
	fmt.Fprintln(os.Stderr, "error:", err)
	os.Exit(1)
}
