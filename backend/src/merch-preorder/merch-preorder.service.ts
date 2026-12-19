import {
  BadRequestException,
  ForbiddenException,
  Injectable,
  NotFoundException,
} from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import { MerchVariant } from './entities/merch-variant.entity';
import { MerchPreorder } from './entities/merch-preorder.entity';
import { CreateMerchVariantDto } from './dto/create-merch-variant.dto';
import { CreateMerchPreorderDto } from './dto/create-merch-preorder.dto';
import { MerchService } from '../merch/merch.service';
import { TicketsService } from '../tickets/tickets.service';
import { EventsService } from '../events/events.service';

@Injectable()
export class MerchPreorderService {
  constructor(
    @InjectRepository(MerchVariant)
    private readonly variantRepository: Repository<MerchVariant>,
    @InjectRepository(MerchPreorder)
    private readonly preorderRepository: Repository<MerchPreorder>,
    private readonly merchService: MerchService,
    private readonly ticketsService: TicketsService,
    private readonly eventsService: EventsService,
  ) {}

  async createMerchVariant(
    merchItemId: string,
    dto: CreateMerchVariantDto,
    requesterId: string,
  ): Promise<MerchVariant> {
    const merchItem = await this.merchService.getMerchItemById(merchItemId);
    await this.assertOrganizer(merchItem.eventId, requesterId);

    const variant = this.variantRepository.create({
      merchItemId,
      size: dto.size ?? null,
      color: dto.color ?? null,
      stockTotal: dto.stockTotal,
    });
    return this.variantRepository.save(variant);
  }

  async listVariants(merchItemId: string): Promise<MerchVariant[]> {
    return this.variantRepository.find({ where: { merchItemId } });
  }

  /**
   * Reserves `quantity` units of stock for a variant.
   *
   * Uses a single atomic `UPDATE ... WHERE stockReserved + :qty <= stockTotal`
   * instead of a read-then-write, so two concurrent reservations can't both
   * pass an in-memory availability check before either write commits and
   * oversell the variant.
   */
  async reserveVariantStock(variantId: string, quantity: number): Promise<MerchVariant> {
    const result = await this.variantRepository
      .createQueryBuilder()
      .update(MerchVariant)
      .set({ stockReserved: () => '"stockReserved" + :quantity' })
      .where('id = :variantId AND "stockReserved" + :quantity <= "stockTotal"', {
        variantId,
        quantity,
      })
      .execute();

    if (!result.affected) {
      // Either the variant doesn't exist, or the reservation would exceed
      // stockTotal — distinguish the two for a clearer error message.
      await this.getVariantById(variantId);
      throw new BadRequestException('Not enough stock available for this variant');
    }

    return this.getVariantById(variantId);
  }

  async createMerchPreorder(
    dto: CreateMerchPreorderDto,
    buyerId: string,
  ): Promise<MerchPreorder> {
    const variant = await this.getVariantById(dto.variantId);
    const quantity = dto.quantity ?? 1;

    const ticket = await this.ticketsService.getTicketById(dto.ticketId);
    if (ticket.ownerId !== buyerId) {
      throw new ForbiddenException('Only the ticket holder can pre-order with this ticket');
    }

    // Pre-orders are picked up at the event, so the ticket must be for the
    // event selling this merchandise (Issue #1849).
    const merchItem = await this.merchService.getMerchItemById(variant.merchItemId);
    if (ticket.eventId !== merchItem.eventId) {
      throw new BadRequestException(
        'This ticket is not for the event selling this merchandise',
      );
    }

    await this.reserveVariantStock(variant.id, quantity);

    const preorder = this.preorderRepository.create({
      variantId: variant.id,
      ticketId: dto.ticketId,
      buyerId,
      quantity,
      status: 'reserved',
    });
    return this.preorderRepository.save(preorder);
  }

  async confirmPreorderPickup(
    preorderId: string,
    requesterId: string,
  ): Promise<MerchPreorder> {
    const preorder = await this.preorderRepository.findOne({
      where: { id: preorderId },
      relations: ['variant'],
    });
    if (!preorder) {
      throw new NotFoundException(`Pre-order "${preorderId}" not found`);
    }

    const merchItem = await this.merchService.getMerchItemById(preorder.variant.merchItemId);
    await this.assertOrganizer(merchItem.eventId, requesterId);

    if (preorder.status !== 'reserved') {
      throw new BadRequestException('Only reserved pre-orders can be picked up');
    }

    preorder.status = 'picked_up';
    preorder.pickedUpAt = new Date();
    return this.preorderRepository.save(preorder);
  }

  async getVariantById(id: string): Promise<MerchVariant> {
    const variant = await this.variantRepository.findOne({ where: { id } });
    if (!variant) throw new NotFoundException(`Merchandise variant "${id}" not found`);
    return variant;
  }

  private async assertOrganizer(eventId: string, requesterId: string): Promise<void> {
    const event = await this.eventsService.getEventById(eventId);
    if (event.organizerId !== requesterId) {
      throw new ForbiddenException('Only the event organizer can manage merchandise pre-orders');
    }
  }

  // ── Aliases for Issue #1455 ───────────────────────────────────────────
  async create_merch_preorder(dto: CreateMerchPreorderDto, userId: string): Promise<MerchPreorder> {
    return this.createMerchPreorder(dto, userId);
  }

  async reserve_variant_stock(variantId: string, quantity: number): Promise<MerchVariant> {
    return this.reserveVariantStock(variantId, quantity);
  }

  async confirm_preorder_pickup(preorderId: string, organizerId: string): Promise<MerchPreorder> {
    return this.confirmPreorderPickup(preorderId, organizerId);
  }
}
