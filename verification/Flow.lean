/- Independent specification of a one-slot, pure flow fragment.
   This is not an extraction of the current Rust implementation. -/
set_option warningAsError true

inductive Flow where
  | skip
  | stop
  | need (next : Flow)
  | provide (next : Flow)
  | guard (pass : Bool) (next : Flow)
  | branch (left right : Flow)

inductive Outcome where
  | miss
  | done
  | missing
  deriving DecidableEq

def run : Flow → Bool → Outcome
  | .skip, _ => .miss
  | .stop, _ => .done
  | .need next, present => if present then run next present else .missing
  | .provide next, _ => run next true
  | .guard pass next, present => if pass then run next present else .miss
  | .branch left right, present =>
    match run left present with
    | .miss => run right present
    | .done => .done
    | .missing => .missing

def accepts : Flow → Bool → Prop
  | .skip, _ => True
  | .stop, _ => True
  | .need next, present => present = true ∧ accepts next present
  | .provide next, _ => accepts next true
  | .guard pass next, present => if pass then accepts next present else True
  | .branch left right, present => accepts left present ∧ accepts right present

theorem noMissing (flow : Flow) (present : Bool) (h : accepts flow present) :
    run flow present ≠ .missing := by
  induction flow generalizing present with
  | skip => simp [run]
  | stop => simp [run]
  | need next ih =>
    change present = true ∧ accepts next present at h
    cases present with
    | false => simp at h
    | true => exact ih true h.2
  | provide next ih => exact ih true h
  | guard pass next ih =>
    cases pass with
    | false => simp [run]
    | true => exact ih present h
  | branch left right ihl ihr =>
    change accepts left present ∧ accepts right present at h
    have hl := ihl present h.1
    have hr := ihr present h.2
    cases he : run left present with
    | miss => simpa [run, he] using hr
    | done => simp [run, he]
    | missing => exact False.elim (hl he)

theorem branchRollback (left right : Flow) (present : Bool)
    (h : run left present = .miss) :
    run (.branch left right) present = run right present := by
  simp [run, h]

-- Witness: a locally provided dependency cannot escape a failed branch.
example : run (.branch (.provide .skip) (.need .stop)) false = .missing := rfl
example : ¬ accepts (.branch (.provide .skip) (.need .stop)) false := by
  simp [accepts]

#print axioms noMissing
#print axioms branchRollback
