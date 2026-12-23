package main

import (
	"bufio"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"strconv"
	"sync/atomic"
	"time"
)

func main() {
	address := os.Args[1]
	connections, _ := strconv.Atoi(os.Args[2])
	seconds, _ := strconv.Atoi(os.Args[3])
	var served atomic.Int64
	var failed atomic.Int64
	deadline := time.Now().Add(time.Duration(seconds) * time.Second)
	done := make(chan bool)
	for range connections {
		go func() {
			defer func() { done <- true }()
			link, err := net.Dial("tcp", address)
			if err != nil {
				failed.Add(1)
				return
			}
			defer link.Close()
			reader := bufio.NewReader(link)
			for time.Now().Before(deadline) {
				if _, err := link.Write([]byte("GET / HTTP/1.1\r\nHost: bench\r\n\r\n")); err != nil {
					failed.Add(1)
					return
				}
				response, err := http.ReadResponse(reader, nil)
				if err != nil {
					failed.Add(1)
					return
				}
				io.Copy(io.Discard, response.Body)
				response.Body.Close()
				served.Add(1)
			}
		}()
	}
	for range connections {
		<-done
	}
	fmt.Printf("%d connections: %d requests/second, %d failed\n", connections, served.Load()/int64(seconds), failed.Load())
}
