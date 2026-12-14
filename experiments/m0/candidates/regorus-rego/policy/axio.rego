package axio.m0

import rego.v1

# M0.2 acceptance semantics in standard Rego v1 for Candidate 2 (Regorus executing Rego).
# Evaluation time is supplied explicitly via input.context.evaluation_tick; no ambient
# wall-clock, network, or nondeterministic built-ins are used.

unsupported_semantics if {
	input.policy.semantics != "baseline"
}

dependency_graph := {node: neighbors |
	some edge in input.policy.dependencies
	node := edge.from
	neighbors := {e.to |
		some e in input.policy.dependencies
		e.from == node
	}
}

has_dependency_cycle if {
	some edge in input.policy.dependencies
	reachable := graph.reachable(dependency_graph, {edge.to})
	edge.from in reachable
}

has_duplicate_identity if {
	some i, a in input.observations
	some j, b in input.observations
	i != j
	a.identity == b.identity
	a != b
}

evaluation_error := {
	"schema": "axio.m0.2.error/1",
	"result_kind": "evaluation_error",
	"evaluator_semantics": "axio.m0.2.eval/1",
	"policy_id": input.policy.id,
	"subject_id": input.subject.id,
	"error_category": "unsupported-semantics",
	"reason": "policy.unsupported_semantics",
} if {
	unsupported_semantics
} else := {
	"schema": "axio.m0.2.error/1",
	"result_kind": "evaluation_error",
	"evaluator_semantics": "axio.m0.2.eval/1",
	"policy_id": input.policy.id,
	"subject_id": input.subject.id,
	"error_category": "invalid-policy",
	"reason": "policy.dependency_cycle",
} if {
	has_dependency_cycle
} else := {
	"schema": "axio.m0.2.error/1",
	"result_kind": "evaluation_error",
	"evaluator_semantics": "axio.m0.2.eval/1",
	"policy_id": input.policy.id,
	"subject_id": input.subject.id,
	"error_category": "duplicate-identity",
	"reason": "evidence.duplicate_identity",
} if {
	has_duplicate_identity
}

is_trusted_producer(ob, producer) if {
	some trusted in input.context.trusted_producers[ob]
	trusted == producer
}

applicable_observations(ob) := [obs |
	some obs in input.observations
	obs.obligation == ob
	obs.repository == input.subject.repository
	obs.pull_request == input.subject.pull_request
	obs.target == input.subject.target
	obs.base == input.subject.base
	obs.head == input.subject.head
	obs.integration == input.subject.integration
	is_trusted_producer(ob, obs.producer)
	obs.tick >= input.context.window_start_tick
	obs.tick <= input.context.window_end_tick
	obs.tick <= input.context.evaluation_tick
	obs.collection == "complete"
]

outcome_polarity("ci", "success") := "met"
outcome_polarity("ci", "failure") := "failed"
outcome_polarity("review", "approved") := "met"
outcome_polarity("review", "changes_requested") := "failed"

latest_observations(ob) := latest if {
	apps := applicable_observations(ob)
	count(apps) > 0
	attempts := [o.attempt | some o in apps]
	top := max(attempts)
	latest := [o |
		some o in apps
		o.attempt == top
	]
}

obligation_evidence_ids(ob) := sort([id |
	some id in {o.identity | some o in latest_observations(ob)}
])

obligation_polarities(ob) := {p |
	some o in latest_observations(ob)
	p := outcome_polarity(ob, o.outcome)
}

evaluate_obligation(ob) := {
	"id": ob,
	"state": "unknown",
	"reason": "evidence.missing",
	"evidence": [],
} if {
	count(applicable_observations(ob)) == 0
} else := {
	"id": ob,
	"state": "unknown",
	"reason": "evidence.contradiction",
	"evidence": obligation_evidence_ids(ob),
} if {
	polarities := obligation_polarities(ob)
	"met" in polarities
	"failed" in polarities
} else := {
	"id": ob,
	"state": "met",
	"reason": "evidence.satisfied",
	"evidence": obligation_evidence_ids(ob),
} if {
	polarities := obligation_polarities(ob)
	polarities == {"met"}
} else := {
	"id": ob,
	"state": "failed",
	"reason": "evidence.failed",
	"evidence": obligation_evidence_ids(ob),
} if {
	polarities := obligation_polarities(ob)
	polarities == {"failed"}
} else := {
	"id": ob,
	"state": "unknown",
	"reason": "evidence.missing",
	"evidence": obligation_evidence_ids(ob),
}

required_ids := sort([ob | some ob in {r | some r in input.policy.required}])

obligation_map := {ob: evaluate_obligation(ob) | some ob in required_ids}

obligations_list := [obligation_map[ob] | some ob in required_ids]

default ordinary_eligible := false

ordinary_eligible if {
	count(required_ids) > 0
	every ob in required_ids {
		obligation_map[ob].state == "met"
	}
}

grant_applies if {
	input.grant != null
	some issuer in input.context.trusted_grant_issuers
	issuer == input.grant.issuer
	input.grant.policy == input.policy.id
	input.grant.subject == input.subject.id
	some req in required_ids
	req == input.grant.obligation
	some allowed in input.policy.exception_allowed
	allowed == input.grant.obligation
	input.context.evaluation_tick >= input.grant.first_tick
	input.context.evaluation_tick <= input.grant.last_tick
	obligation_map[input.grant.obligation].state == "failed"
}

exception_record := {
	"grant_issuer": input.grant.issuer,
	"obligation": input.grant.obligation,
	"original_state": "failed",
	"reason": input.grant.reason,
	"remediation": input.grant.remediation,
	"validity_interval": [input.grant.first_tick, input.grant.last_tick],
} if {
	grant_applies
} else := null

obligation_effectively_met(ob) if {
	obligation_map[ob].state == "met"
}

obligation_effectively_met(ob) if {
	grant_applies
	input.grant.obligation == ob
}

default effective_eligible := false

effective_eligible if {
	count(required_ids) > 0
	every ob in required_ids {
		obligation_effectively_met(ob)
	}
}

result := evaluation_error if {
	evaluation_error
} else := {
	"schema": "axio.m0.2.receipt/1",
	"result_kind": "receipt",
	"evaluator_semantics": "axio.m0.2.eval/1",
	"policy_id": input.policy.id,
	"subject_id": input.subject.id,
	"obligations": obligations_list,
	"ordinary_eligibility": ordinary_eligible,
	"effective_eligibility": effective_eligible,
	"exception": exception_record,
}
