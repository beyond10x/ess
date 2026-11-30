// Drives the Go behaviour synthesized from the row-set probe of tests/row_sets_generated.rs over
// the generated in-memory storage, with the caller's account and the assigned identities supplied
// here: the only things the specification leaves to the implementor.
//
// One request per line, tab-separated: the command, the account of the caller it is sent as, then
// its input as field=value. The answer is the declared outcome's name, or "none: <why>" for the
// typed refusal of a request no declared branch answers.
package main

import (
	"bufio"
	"fmt"
	"os"
	"strconv"
	"strings"

	"example.invalid/rows/server"
	"example.invalid/rows/types/behaviour"
	"example.invalid/rows/types/obligation"
	"example.invalid/rows/types/primitives"
	"example.invalid/rows/types/shelf"
)

type caller struct {
	account string
	minted  int
}

// CallerAccountId is the account the request is sent as; "-" is a caller whose credential states
// none.
func (c *caller) CallerAccountId() (string, bool) { return c.account, c.account != "-" }

func (c *caller) GenerateRowsShelfItemId() shelf.ItemId {
	c.minted++
	return shelf.NewItemId(primitives.NewUuid(fmt.Sprintf("00000000-0000-4000-8000-%012d", c.minted)))
}

func main() {
	who := &caller{}
	ports := server.NewMemoryPorts()
	ports.Context = who
	system := behaviour.New(ports)
	scanner := bufio.NewScanner(os.Stdin)
	for scanner.Scan() {
		fields := strings.Split(scanner.Text(), "\t")
		command := fields[0]
		who.account = fields[1]
		values := map[string]string{}
		for _, pair := range fields[2:] {
			name, value, _ := strings.Cut(pair, "=")
			values[name] = value
		}
		integer := func(name string) int64 {
			parsed, err := strconv.ParseInt(values[name], 10, 64)
			if err != nil {
				panic(err)
			}
			return parsed
		}
		var answer string
		// The typed refusal, nil where the request is answered.
		var err *obligation.UnmetObligation
		switch command {
		case "rows.shelf.Shelve":
			input := shelf.Shelve{Owner: values["owner"], AccountId: values["account_id"], Size: integer("size")}
			if label, ok := values["label"]; ok {
				input.Label = &label
			}
			var outcome shelf.ShelveOutcome
			outcome, err = system.Shelve(input)
			if _, ok := outcome.(shelf.ShelveOutcomeShelved); ok {
				answer = "shelved"
			}
		case "rows.shelf.Claim":
			var outcome shelf.ClaimOutcome
			outcome, err = system.Claim(shelf.Claim{Owner: values["owner"]})
			switch outcome.(type) {
			case shelf.ClaimOutcomeClaimed:
				answer = "claimed"
			case shelf.ClaimOutcomeFree:
				answer = "free"
			}
		case "rows.shelf.Crowd":
			var outcome shelf.CrowdOutcome
			outcome, err = system.Crowd(shelf.Crowd{Owner: values["owner"]})
			switch outcome.(type) {
			case shelf.CrowdOutcomeCrowded:
				answer = "crowded"
			case shelf.CrowdOutcomeRoomy:
				answer = "roomy"
			}
		case "rows.shelf.Fit":
			var outcome shelf.FitOutcome
			outcome, err = system.Fit(shelf.Fit{Owner: values["owner"], Limit: integer("limit")})
			switch outcome.(type) {
			case shelf.FitOutcomeFits:
				answer = "fits"
			case shelf.FitOutcomeTooBig:
				answer = "too-big"
			}
		case "rows.shelf.Unlabelled":
			var outcome shelf.UnlabelledOutcome
			outcome, err = system.Unlabelled(shelf.Unlabelled{Label: values["label"]})
			switch outcome.(type) {
			case shelf.UnlabelledOutcomeUnlabelled:
				answer = "unlabelled"
			case shelf.UnlabelledOutcomeLabelled:
				answer = "labelled"
			}
		default:
			panic("not a command of the probe: " + command)
		}
		if err != nil {
			answer = "none: " + err.Error()
		}
		fmt.Println(answer)
	}
}
