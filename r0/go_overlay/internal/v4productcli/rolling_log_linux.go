//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"bufio"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"time"

	"golang.org/x/sys/unix"
)

// A selected Linux file is owned by this process, not by a shell redirect.
// One current file plus one previous file, with a strict per-file byte cap.
const linuxLogFileLimit int64 = 4 << 20

type rollingLinuxLog struct {
	path  string
	limit int64
	used  int64
	file  *os.File
}

// Keep the recent tail if an explicitly chosen old log already exceeds the
// cap. This is cold start only; no per-packet work or background polling.
func openLimitedLinuxLog(path string, create bool, limit int64) (*os.File, int64, error) {
	flags := os.O_RDWR | unix.O_NOFOLLOW
	if create {
		flags |= os.O_CREATE
	}
	f, err := os.OpenFile(path, flags, 0600)
	if err != nil {
		return nil, 0, err
	}
	fail := func(e error) (*os.File, int64, error) {
		_ = f.Close()
		return nil, 0, e
	}
	st, err := f.Stat()
	if err != nil {
		return fail(err)
	}
	if !st.Mode().IsRegular() {
		return fail(fmt.Errorf("log path must be a regular file"))
	}
	size := st.Size()
	if size > limit {
		tail := make([]byte, int(limit))
		if _, err = f.ReadAt(tail, size-limit); err != nil {
			return fail(err)
		}
		if _, err = f.WriteAt(tail, 0); err != nil {
			return fail(err)
		}
		if err = f.Truncate(limit); err != nil {
			return fail(err)
		}
		size = limit
	}
	if _, err = f.Seek(size, io.SeekStart); err != nil {
		return fail(err)
	}
	return f, size, nil
}

func openRollingLinuxLog(path string, limit int64) (*rollingLinuxLog, error) {
	if err := os.MkdirAll(filepath.Dir(path), 0755); err != nil {
		return nil, err
	}
	// Normalize a pre-existing previous file too; only the two selected log
	// files are ever touched.
	old, _, err := openLimitedLinuxLog(path+".previous", false, limit)
	if err == nil {
		_ = old.Close()
	} else if !os.IsNotExist(err) {
		return nil, err
	}
	f, size, err := openLimitedLinuxLog(path, true, limit)
	if err != nil {
		return nil, err
	}
	return &rollingLinuxLog{path: path, limit: limit, used: size, file: f}, nil
}

func (r *rollingLinuxLog) close() {
	if r.file != nil {
		_ = r.file.Close()
		r.file = nil
	}
}

func (r *rollingLinuxLog) rotate() error {
	r.close()
	// Linux rename replaces the previous file in one operation.
	if err := os.Rename(r.path, r.path+".previous"); err != nil {
		return err
	}
	f, err := os.OpenFile(r.path, os.O_WRONLY|os.O_CREATE|os.O_EXCL|unix.O_NOFOLLOW, 0600)
	if err != nil {
		return err
	}
	r.file, r.used = f, 0
	return nil
}

func (r *rollingLinuxLog) append(p []byte) error {
	// Normally p is one complete log line. Roll before that line so it stays
	// together. A very large line may span the cap, but never grows a file.
	if len(p) != 0 && int64(len(p)) <= r.limit && r.used+int64(len(p)) > r.limit {
		if err := r.rotate(); err != nil {
			return err
		}
	}
	for len(p) != 0 {
		if r.used == r.limit {
			if err := r.rotate(); err != nil {
				return err
			}
		}
		n := min(len(p), int(r.limit-r.used))
		written, err := r.file.Write(p[:n])
		r.used += int64(written)
		if err != nil {
			return err
		}
		if written != n {
			return io.ErrShortWrite
		}
		p = p[n:]
	}
	return nil
}

// startLinuxRollingLog captures both actual process descriptors: Go's log
// and fmt calls and Rust's println/eprintln share one blocking pipe. The
// reader wakes only for log traffic. Existing ordinary stdout/stderr and
// journald behavior are unchanged when the caller does not select a file.
func startLinuxRollingLog(path string) (func(), error) {
	sink, err := openRollingLinuxLog(path, linuxLogFileLimit)
	if err != nil {
		return nil, err
	}
	oldOut, err := unix.FcntlInt(1, unix.F_DUPFD_CLOEXEC, 3)
	if err != nil {
		sink.close()
		return nil, err
	}
	oldErr, err := unix.FcntlInt(2, unix.F_DUPFD_CLOEXEC, 3)
	if err != nil {
		_ = unix.Close(oldOut)
		sink.close()
		return nil, err
	}
	originalErr := os.NewFile(uintptr(oldErr), "wbd-original-stderr")
	reader, writer, err := os.Pipe()
	if err != nil {
		_ = originalErr.Close()
		_ = unix.Close(oldOut)
		sink.close()
		return nil, err
	}
	fail := func(e error) (func(), error) {
		_ = reader.Close()
		_ = writer.Close()
		_ = originalErr.Close()
		_ = unix.Close(oldOut)
		sink.close()
		return nil, e
	}
	fd := int(writer.Fd())
	// Rust and Go write the ordinary stdout/stderr descriptors directly.
	// Make the shared write end blocking, independent of Go pipe polling.
	if err = unix.SetNonblock(fd, false); err != nil {
		return fail(err)
	}
	if err = unix.Dup3(fd, 1, 0); err != nil {
		return fail(err)
	}
	if err = unix.Dup3(fd, 2, 0); err != nil {
		_ = unix.Dup3(oldOut, 1, 0)
		return fail(err)
	}
	_ = writer.Close()

	done := make(chan struct{})
	go func() {
		defer close(done)
		defer reader.Close()
		defer sink.close()
		lines := bufio.NewReaderSize(reader, 64<<10)
		logFailed := false
		for {
			line, readErr := lines.ReadSlice('\n')
			if len(line) != 0 && !logFailed {
				if e := sink.append(line); e != nil {
					// Keep draining an unavailable log sink: disk failure
					// must not stall the existing data-plane owner or Stop.
					logFailed = true
					fmt.Fprintf(originalErr, "WBD_LOG_FILE_WRITE_FAILED: %v\n", e)
					sink.close()
				}
			}
			if readErr != nil && readErr != bufio.ErrBufferFull {
				break
			}
		}
	}()

	return func() {
		// Registered before the product's native/OS owner cleanup defers;
		// their final receipts reach the file before stdout/stderr are restored.
		if e := unix.Dup3(oldOut, 1, 0); e != nil {
			fmt.Fprintf(originalErr, "WBD_LOG_FILE_RESTORE_FAILED: %v\n", e)
			_ = unix.Close(1)
		}
		if e := unix.Dup3(oldErr, 2, 0); e != nil {
			fmt.Fprintf(originalErr, "WBD_LOG_FILE_RESTORE_FAILED: %v\n", e)
			_ = unix.Close(2)
		}
		_ = unix.Close(oldOut)
		// Normal closure drains the pipe to EOF; an abnormal inherited
		// descriptor or blocked filesystem must not hold the process hostage.
		timer := time.NewTimer(2 * time.Second)
		defer timer.Stop()
		select {
		case <-done:
		case <-timer.C:
			_ = reader.Close()
			fmt.Fprintln(originalErr, "WBD_LOG_FILE_DRAIN_TIMEOUT")
		}
		_ = originalErr.Close()
	}, nil
}
