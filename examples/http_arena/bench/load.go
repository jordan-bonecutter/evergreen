// A load generator for the contest entry, shaped like the contest's profiles.
//
//	load ADDRESS CONNECTIONS SECONDS PROFILE [RATE]
//
// PROFILE is baseline (GET, POST with Content-Length and chunked POST in turn, kept alive),
// limited (the same, ten requests to a connection), delay (GET /delay/10),
// json (GET /json/50?m=3), gzip (the same asking for gzip), round (POST /json?k= with documents
// of several shapes), echo (POST /echo with 100 KB), or a path starting with "/".
// RATE, when given, paces the whole run to that many requests a second and reports latency.
// An ADDRESS that starts with "tls:" is spoken to over TLS 1.3, its certificate unchecked.
package main

import (
	"bufio"
	"bytes"
	"crypto/tls"
	"fmt"
	"io"
	"net"
	"os"
	"sort"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"
)

var served, failed, received atomic.Int64

func document(seed int) string {
	var text strings.Builder
	text.WriteString(`{"version":4,"tags":["a","b","c","d"],"orders":[`)
	for order := range 8 + seed%5 {
		if order > 0 {
			text.WriteString(",")
		}
		fmt.Fprintf(&text, `{"uid":%d,"name":"order \"%d\" of caf\u00e9","paid":%v,"note":null,"total":%d.25,"lines":[`,
			482913077+order*seed, order, order%2 == 0, order*17)
		for line := range 3 + (order+seed)%7 {
			if line > 0 {
				text.WriteString(",")
			}
			fmt.Fprintf(&text, `{"sku":"SKU-%05d","count":%d,"price":%d.5}`, line*seed, line, line*3)
		}
		text.WriteString("]}")
	}
	text.WriteString("]}")
	return text.String()
}

func posted(path string, body string) []byte {
	return []byte("POST " + path + " HTTP/1.1\r\nHost: localhost:8080\r\nContent-Type: application/json\r\nContent-Length: " +
		strconv.Itoa(len(body)) + "\r\n\r\n" + body)
}

func requests(profile string) ([][]byte, int) {
	get := "GET /baseline11?a=13&b=42 HTTP/1.1\r\nHost: localhost:8080\r\n\r\n"
	post := "POST /baseline11?a=13&b=42 HTTP/1.1\r\nHost: localhost:8080\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\n20"
	chunked := "POST /baseline11?a=13&b=42 HTTP/1.1\r\nHost: localhost:8080\r\nContent-Type: text/plain\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n20\r\n0\r\n\r\n"
	one := func(path, extra string) [][]byte {
		return [][]byte{[]byte("GET " + path + " HTTP/1.1\r\nHost: localhost:8080\r\n" + extra + "\r\n")}
	}
	switch profile {
	case "baseline":
		return [][]byte{[]byte(get), []byte(post), []byte(chunked)}, 0
	case "limited":
		return [][]byte{[]byte(get), []byte(post), []byte(chunked)}, 10
	case "delay":
		return one("/delay/10", ""), 0
	case "json":
		return one("/json/50?m=3", ""), 0
	case "round":
		var wire [][]byte
		for seed := range 16 {
			wire = append(wire, posted("/json?k="+strconv.Itoa(seed*7919), document(seed+1)))
		}
		return wire, 25
	case "echo":
		return [][]byte{posted("/echo", strings.Repeat("0123456789", 10000))}, 0
	case "gzip":
		return one("/json/50?m=3", "Accept-Encoding: gzip, br\r\n"), 25
	}
	return one(profile, ""), 0
}

func answer(reader *bufio.Reader) error {
	length := 0
	first := true
	for {
		line, err := reader.ReadSlice('\n')
		if err != nil {
			return err
		}
		if first {
			if len(line) < 12 || line[9] != '2' {
				return fmt.Errorf("status %q", line)
			}
			first = false
		}
		if len(line) <= 2 {
			break
		}
		if len(line) > 16 && bytes.EqualFold(line[:15], []byte("content-length:")) {
			length, _ = strconv.Atoi(string(bytes.TrimSpace(line[15:])))
		}
	}
	received.Add(int64(length))
	_, err := reader.Discard(length)
	return err
}

func main() {
	address, secure := strings.CutPrefix(os.Args[1], "tls:")
	connections, _ := strconv.Atoi(os.Args[2])
	seconds, _ := strconv.Atoi(os.Args[3])
	wire, each := requests(os.Args[4])
	rate := 0
	if len(os.Args) > 5 {
		rate, _ = strconv.Atoi(os.Args[5])
	}
	deadline := time.Now().Add(time.Duration(seconds) * time.Second)
	var waits []time.Duration
	var lock sync.Mutex
	var group sync.WaitGroup
	for index := range connections {
		group.Add(1)
		go func() {
			defer group.Done()
			var mine []time.Duration
			gap := time.Duration(0)
			if rate > 0 {
				gap = time.Duration(int64(time.Second) * int64(connections) / int64(rate))
				time.Sleep(gap * time.Duration(index) / time.Duration(connections))
			}
			next := time.Now()
			sent := index
			for time.Now().Before(deadline) {
				var link net.Conn
				var err error
				if secure {
					link, err = tls.Dial("tcp", address, &tls.Config{InsecureSkipVerify: true, MinVersion: tls.VersionTLS13})
				} else {
					link, err = net.Dial("tcp", address)
				}
				if err != nil {
					failed.Add(1)
					return
				}
				reader := bufio.NewReaderSize(link, 1<<15)
				for used := 0; (each == 0 || used < each) && time.Now().Before(deadline); used++ {
					if gap > 0 {
						time.Sleep(time.Until(next))
					}
					began := time.Now()
					if _, err := link.Write(wire[sent%len(wire)]); err != nil {
						failed.Add(1)
						break
					}
					sent++
					if err := answer(reader); err != nil {
						if err != io.EOF {
							failed.Add(1)
						}
						break
					}
					served.Add(1)
					if gap > 0 {
						mine = append(mine, time.Since(began))
						next = next.Add(gap)
					}
				}
				link.Close()
			}
			lock.Lock()
			waits = append(waits, mine...)
			lock.Unlock()
		}()
	}
	group.Wait()
	fmt.Printf("%d connections: %d requests/second, %d failed, %d body bytes/request", connections,
		served.Load()/int64(seconds), failed.Load(), received.Load()/max(served.Load(), 1))
	if len(waits) > 0 {
		sort.Slice(waits, func(a, b int) bool { return waits[a] < waits[b] })
		fmt.Printf(", p50 %v p99 %v", waits[len(waits)/2], waits[len(waits)*99/100])
	}
	fmt.Println()
}
