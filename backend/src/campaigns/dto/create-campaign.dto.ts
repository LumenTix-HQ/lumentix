import { IsNotEmpty, IsString, IsUUID } from 'class-validator';
import { ApiProperty } from '@nestjs/swagger';

export class CreateCampaignDto {
  @ApiProperty({ description: 'Campaign name', example: 'Early Bird Reminder' })
  @IsString()
  @IsNotEmpty()
  name!: string;

  @ApiProperty({ description: 'Event this campaign is associated with' })
  @IsUUID()
  eventId!: string;
}
