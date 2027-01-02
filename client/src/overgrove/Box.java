package overgrove;

import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.inventory.tooltip.ClientTooltipComponent;
import net.minecraft.core.NonNullList;
import net.minecraft.core.component.DataComponents;
import net.minecraft.world.inventory.tooltip.TooltipComponent;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.ShulkerBoxBlock;

/** What is inside a shulker box, as its tooltip shows it. */
public record Box(NonNullList<ItemStack> items) implements TooltipComponent, ClientTooltipComponent {
    public static Box of(ItemStack stack) {
        if (!(stack.getItem() instanceof BlockItem item) || !(item.getBlock() instanceof ShulkerBoxBlock)) return null;
        var held = stack.get(DataComponents.CONTAINER);
        if (held == null || held.nonEmptyItemCopyStream().findAny().isEmpty()) return null;
        NonNullList<ItemStack> items = NonNullList.withSize(27, ItemStack.EMPTY);
        held.copyInto(items);
        return new Box(items);
    }

    @Override
    public int getHeight(Font font) {
        return 3 * 18 + 4;
    }

    @Override
    public int getWidth(Font font) {
        return 9 * 18;
    }

    @Override
    public void extractImage(Font font, int x, int y, int w, int h, GuiGraphicsExtractor g) {
        for (int i = 0; i < items.size(); i++) {
            int sx = x + i % 9 * 18, sy = y + i / 9 * 18;
            g.fill(sx, sy, sx + 17, sy + 17, 0x30FFFFFF);
            if (items.get(i).isEmpty()) continue;
            g.item(items.get(i), sx, sy);
            g.itemDecorations(font, items.get(i), sx, sy);
        }
    }
}
