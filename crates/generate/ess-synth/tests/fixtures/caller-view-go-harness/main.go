// Drives the Go query synthesized from caller-view-rows.yaml, a view whose filter reads
// caller.account_id, over the generated in-memory storage, with the caller's account and the
// assigned identities supplied here: the only things the specification leaves to the implementor.
//
// One request per line, tab-separated: "write", the caller's account and the note's text, answered
// "written"; or "read" and the caller's account, answered "rows: " and the texts read, comma
// separated. A refusal is answered "none: <why>". The account "-" is a caller whose credential
// states none.
package main

import (
	"bufio"
	"fmt"
	"os"
	"strings"

	"example.invalid/example/server"
	"example.invalid/example/types/behaviour"
	"example.invalid/example/types/obligation"
	"example.invalid/example/types/primitives"
	"example.invalid/example/types/v"
)

type caller struct {
	account string
	minted  int
}

// CallerAccountId is the account the request is sent as; "-" is a caller whose credential states
// none.
func (c *caller) CallerAccountId() (string, bool) { return c.account, c.account != "-" }

func (c *caller) GenerateExampleVNoteId() v.NoteId {
	c.minted++
	return v.NewNoteId(primitives.NewUuid(fmt.Sprintf("00000000-0000-4000-8000-%012d", c.minted)))
}

func main() {
	who := &caller{}
	ports := server.NewMemoryPorts()
	ports.Context = who
	system := behaviour.New(ports)
	scanner := bufio.NewScanner(os.Stdin)
	for scanner.Scan() {
		fields := strings.Split(scanner.Text(), "\t")
		who.account = fields[1]
		var answer string
		// The typed refusal, nil where the request is answered.
		var err *obligation.UnmetObligation
		switch fields[0] {
		case "write":
			var outcome v.WriteOutcome
			outcome, err = system.Write(v.Write{Text: fields[2]})
			if _, ok := outcome.(v.WriteOutcomeWritten); ok {
				answer = "written"
			}
		case "read":
			var rows []v.MyNotes
			rows, err = system.MyNotes()
			texts := make([]string, 0, len(rows))
			for _, row := range rows {
				texts = append(texts, row.Text)
			}
			answer = "rows: " + strings.Join(texts, ",")
		default:
			panic("not a request of the probe: " + fields[0])
		}
		if err != nil {
			answer = "none: " + err.Error()
		}
		fmt.Println(answer)
	}
}
