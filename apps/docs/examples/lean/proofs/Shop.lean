import DimModel

-- Only the API initiates writes to the orders database in this model.
theorem ordersWriter :
    DimModel.relations.filter (fun (_, _, op, dst) => op == "write" && dst == "shop.db") =
      [("persist", "shop.api", "write", "shop.db")] := by decide

theorem ordersStorage :
    ("shop.db", "database") ∈ DimModel.containerRoles := by decide

theorem ordersPayload :
    ("persist", "push", "string") ∈ DimModel.dataFlows := by decide
