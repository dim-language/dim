pub struct Item {
    pub quantity: u32,
    pub price: u32,
}

pub fn calculate_total(items: Vec<Item>) -> u64 {
    items
        .iter()
        .map(|item| u64::from(item.quantity) * u64::from(item.price))
        .sum()
}
