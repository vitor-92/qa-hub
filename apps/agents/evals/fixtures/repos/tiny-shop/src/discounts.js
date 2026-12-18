/**
 * Coupons give a percentage off orders from 50.00 to 500.00, inclusive.
 * Returns the discount amount.
 */
export function couponDiscount(orderTotal, percent) {
  if (orderTotal < 50 || orderTotal > 500) {
    return 0;
  }
  return Math.round(orderTotal * percent) / 100;
}
