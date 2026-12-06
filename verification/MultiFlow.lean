/- Independent, arbitrary-type-set semantics. This is a specification,
   not a proof of the existing Rust analyzer. -/
set_option warningAsError true

namespace MultiFlow

abbrev Env := Nat → Bool

def bind (env : Env) (key : Nat) : Env :=
  fun k => if k = key then true else env k

inductive Flow where
  | skip
  | stop
  | need (key : Nat) (next : Flow)
  | provide (key : Nat) (next : Flow)
  | guard (pass : Bool) (next : Flow)
  | branch (left right : Flow)

inductive Outcome where
  | miss
  | done
  | missing (key : Nat)
  deriving DecidableEq

def run : Flow → Env → Outcome
  | .skip, _ => .miss
  | .stop, _ => .done
  | .need key next, env => if env key then run next env else .missing key
  | .provide key next, env => run next (bind env key)
  | .guard pass next, env => if pass then run next env else .miss
  | .branch left right, env =>
    match run left env with
    | .miss => run right env
    | .done => .done
    | .missing key => .missing key

def accepts : Flow → Env → Prop
  | .skip, _ => True
  | .stop, _ => True
  | .need key next, env => env key = true ∧ accepts next env
  | .provide key next, env => accepts next (bind env key)
  | .guard pass next, env => if pass then accepts next env else True
  | .branch left right, env => accepts left env ∧ accepts right env

theorem noMissing (flow : Flow) (env : Env) (key : Nat)
    (h : accepts flow env) : run flow env ≠ .missing key := by
  induction flow generalizing env key with
  | skip => simp [run]
  | stop => simp [run]
  | need k next ih =>
    change env k = true ∧ accepts next env at h
    simpa [run, h.1] using ih env key h.2
  | provide k next ih => exact ih (bind env k) key h
  | guard pass next ih =>
    cases pass with
    | false => simp [run]
    | true => exact ih env key h
  | branch left right ihl ihr =>
    change accepts left env ∧ accepts right env at h
    have hr := ihr env key h.2
    cases he : run left env with
    | miss => simpa [run, he] using hr
    | done => simp [run, he]
    | missing k =>
      exact False.elim (ihl env k h.1 he)

theorem branchRollback (left right : Flow) (env : Env)
    (h : run left env = .miss) :
    run (.branch left right) env = run right env := by
  simp [run, h]

theorem bindPreservesOther (env : Env) (key other : Nat) (h : other ≠ key) :
    bind env key other = env other := by
  simp [bind, h]

theorem bindProvides (env : Env) (key : Nat) :
    bind env key key = true := by
  simp [bind]

example : run (.branch (.provide 1 .skip) (.need 1 .stop)) (fun _ => false)
    = .missing 1 := rfl
example : run (.provide 1 (.need 1 .stop)) (fun _ => false) = .done := rfl

#print axioms noMissing
#print axioms branchRollback
#print axioms bindPreservesOther
#print axioms bindProvides

end MultiFlow
