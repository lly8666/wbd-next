//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"errors"
	"log"
	"runtime"
	"strings"
)

// Causes remain available to the CLI; only app-owned enum labels enter the
// Android receipt. Nothing from the error body, argv or kernel is printed here.
type androidStartupFault struct {
	class string
	cause error
}

func (e *androidStartupFault) Error() string { return e.cause.Error() }
func (e *androidStartupFault) Unwrap() error { return e.cause }

func startupFault(class string, cause error) error {
	return &androidStartupFault{class: class, cause: cause}
}

func startupClass(err error, defaultClass string) string {
	var fault *androidStartupFault
	if errors.As(err, &fault) {
		return fault.class
	}
	return defaultClass
}

func androidStartupLog(role, event, class string) {
	if runtime.GOOS != "android" || role != "client" {
		return
	}
	if class == "" {
		log.Printf("V4_PUBLIC_ANDROID_%s role=client", event)
	} else {
		log.Printf("V4_PUBLIC_ANDROID_%s role=client class=%s", event, class)
	}
}

func androidArgumentClass(err error) string {
	if class := startupClass(err, ""); class != "" {
		return class
	}
	// Match only fixed validation error prefixes. The selected class is a
	// constant; neither a CLI argument nor an OS error becomes a marker.
	message := err.Error()
	for _, rule := range []struct{ prefix, class string }{
		{"invalid password-file:", "PASSWORD_FILE"},
		{"invalid route-key-file:", "ROUTE_KEY_FILE"},
		{"invalid route-key-hex-file:", "ROUTE_KEY_FILE"},
		{"invalid/persisted route-key:", "ROUTE_KEY_VALUE"},
		{"route-key (8..32 alphanumeric)", "REQUIRED_COLD_SETTINGS"},
		{"installation-id-file:", "INSTALLATION_ID"},
		{"tls-ca-pem", "TLS_CA_FILE"},
		{"peer-ip", "PEER_ADDRESS"},
		{"local-ip", "PEER_ADDRESS"},
		{"client local-ip", "PEER_ADDRESS"},
		{"dns.direct", "PEER_ADDRESS"},
		{"IPv6 outer-mtu", "MTU"},
	} {
		if strings.HasPrefix(message, rule.prefix) {
			return rule.class
		}
	}
	return "OTHER"
}
