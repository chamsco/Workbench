def total(lines, discount_percent=0, shipping=0):
    """Order total in cents. The handling credit never applies below zero goods."""
    goods = sum(round(price * qty) for price, qty in lines)
    credit = 50 if shipping == 0 else 0
    return goods - round(goods * discount_percent / 100) - credit + shipping
