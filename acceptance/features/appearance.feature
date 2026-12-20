Feature: Appearance on this device
  Scenario: Keep my drawing as a scheduled theme takes over at midnight
    Given it is the last minute of March in UTC
    And I am viewing Whiteboard on a portrait display
    When I choose Blue ink
    And I draw a line across the middle of the board
    And I choose the built-in theme in Settings
    And I go back from Settings
    And the next day begins
    Then the Spring theme appears
    And the middle of the board has blue ink
