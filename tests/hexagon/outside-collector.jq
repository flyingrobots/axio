# Public release-input/1, mapping sections 1 and 3. Only the published candidate is read.
["generation","governance","installation","inventory","isolation","refusal","runtime"] as $families |
($candidate[0] | del(.package,.build) | .id = "ax-subject/1:83c63488d49420626f9f7600d2761ecb2cb9494d95e1382fb24a1ec2ebf4a70a") as $subject |
{
  schema: "axio.release.input/1",
  subject: $subject,
  context: {
    window_start_tick: 10, window_end_tick: 20, evaluation_tick: 20,
    trusted_producers: (reduce $families[] as $family ({}; .[$family] = ["fixture-collector","outside-collector"])),
    trusted_grant_issuers: []
  },
  policy: {
    id: "hexagon:two-collectors:1", semantics: "axio.release.eval/1", required: $families,
    dependencies: {}, exception_allowed: false, nonwaivable: ["inventory"],
    obligation_specs: (reduce $families[] as $family ({}; .[$family] = {positive_outcomes:["pass"],adverse_outcomes:["fail"]}))
  },
  observations: [$families[] as $family | {
    identity: ("outside/" + $family + "/1"), obligation: $family, producer: "outside-collector",
    subject_id: $subject.id, repository: $subject.repository, version: $subject.version,
    source_commit: $subject.source_commit, target_registry: $subject.target_registry,
    artifact_manifest_digest: "9cb0a52f5a0d57f8b5e526d3f7649caf424a8bd9033622fe20f76fc28ea589c7",
    attempt: 1, tick: 20, collection: "complete", outcome: "pass"
  }],
  grant: null
}
