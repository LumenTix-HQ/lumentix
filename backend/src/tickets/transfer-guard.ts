import { BadRequestException, ForbiddenException } from '@nestjs/common';
import { TicketEntity } from './entities/ticket.entity';

/** Rules every change of owner requested by a holder has to pass. */
export function assertTransferable(
  ticket: TicketEntity,
  senderId: string,
  event: { startDate: Date | string },
): void {
  if (ticket.ownerId !== senderId) {
    throw new ForbiddenException('You do not own this ticket');
  }
  if (ticket.status !== 'valid') {
    throw new BadRequestException(
      `Ticket cannot be transferred (status: ${ticket.status})`,
    );
  }
  if (new Date(event.startDate) <= new Date()) {
    throw new BadRequestException(
      'Cannot transfer a ticket after the event has started',
    );
  }
  if (ticket.isListed) {
    throw new BadRequestException('Unlist the ticket from resale first');
  }
}
