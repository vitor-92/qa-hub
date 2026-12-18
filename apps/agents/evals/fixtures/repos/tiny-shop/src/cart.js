export class Cart {
  constructor() {
    this.items = [];
  }

  add(sku, price, quantity = 1) {
    if (quantity <= 0) {
      throw new Error("quantity must be positive");
    }
    const existing = this.items.find((item) => item.sku === sku);
    if (existing) {
      existing.quantity += quantity;
    } else {
      this.items.push({ sku, price, quantity });
    }
  }

  total() {
    return this.items.reduce((sum, item) => sum + item.price * item.quantity, 0);
  }

  /** Saves the cart asynchronously, as the real backend would. */
  save(store) {
    setTimeout(() => store.put("cart", this.items), Math.random() * 150);
  }
}
