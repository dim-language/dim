import DimModel

theorem refundExists :
    ("shop.api.payment.refunds.refund", "function") ∈ DimModel.elements := by decide

-- A domain policy, independent of the implementation of refund().
def refund (captured requested : Nat) := min requested captured

theorem refundLimit (captured requested : Nat) :
    refund captured requested ≤ captured := Nat.min_le_right _ _
